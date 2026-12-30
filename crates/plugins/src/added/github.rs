//! What GitHub's API says about a repo. Its answers are untrusted: every value is checked before it
//! is used, and all that can be told before a download is.

use std::path::Path;

use rune_json::Value;

use super::paths::{acts_when_seen, clash, encoded, is_safe};
use super::{Link, Version};
use crate::text::shown;
use crate::{FILE, OLD_FILE};

const MOST_FILES: usize = 200;
/// Of one file and of all, in bytes.
pub const LARGEST: u64 = 5 * 1024 * 1024;
pub const LARGEST_SUM: u64 = 10 * 1024 * 1024;
/// Of a path in a message, in characters.
pub const SHOWN: usize = 60;

/// The network, which tests replace.
pub trait Fetch {
    /// The status and the body of an answer of GitHub's API.
    fn ask(&self, url: &str) -> Result<(u16, String), String>;

    /// Downloads each address into `folder`, as a file named by its number from 0 on.
    fn download(&self, urls: &[String], folder: &Path) -> Result<(), String>;
}

/// A file to download.
#[derive(Debug, PartialEq)]
pub struct Entry {
    /// From the plugin's folder.
    pub path: String,
    pub size: u64,
    pub runs: bool,
}

/// The version that `link` stands for now, and the hash of the tree of its files.
pub fn version(fetch: &dyn Fetch, link: &Link) -> Result<(Version, String), String> {
    let (tag, found) = match &link.at {
        Some(at) => named(fetch, link, at)?,
        None => newest(fetch, link)?,
    };
    let details = found.get("commit");
    let tree = details.and_then(|c| text(c.get("tree")?, "sha"));
    let date = details.and_then(|c| text(c.get("committer")?, "date"));
    let hash = |hash: Option<String>| hash.filter(|h| is_hash(h));
    let (Some(commit), Some(tree), Some(date)) = (
        hash(text(&found, "sha")),
        hash(tree),
        date.and_then(|d| day(&d)),
    ) else {
        return Err(ODD.into());
    };
    Ok((Version { commit, tag, date }, tree))
}

/// The newest release, or the latest commit without one.
fn newest(fetch: &dyn Fetch, link: &Link) -> Result<(Option<String>, Value), String> {
    let Some(release) = ask(fetch, link, "/releases/latest")? else {
        let latest = commit(fetch, link, "HEAD")?;
        return Ok((None, latest.ok_or_else(|| missing(link))?));
    };
    let tag = text(&release, "tag_name").filter(|tag| is_tag(tag));
    let tag = tag.ok_or("GitHub gave no usable name of the release")?;
    let found = commit(fetch, link, &full_ref("tags", &tag))?;
    let gone = || format!("Its latest release has no tag {}", shown(&tag, SHOWN));
    let found = found.ok_or_else(gone)?;
    Ok((Some(tag), found))
}

/// The tag, else the branch, else the commit called `at`.
fn named(fetch: &dyn Fetch, link: &Link, at: &str) -> Result<(Option<String>, Value), String> {
    if let Some(found) = commit(fetch, link, &full_ref("tags", at))? {
        return Ok((Some(at.to_owned()), found));
    }
    let found = match commit(fetch, link, &full_ref("heads", at))? {
        Some(found) => found,
        None => own_commit(fetch, link, at)?,
    };
    Ok((None, found))
}

/// Only one that is part of the default branch: GitHub serves the commits of every fork under the
/// address of the repo itself.
fn own_commit(fetch: &dyn Fetch, link: &Link, at: &str) -> Result<Value, String> {
    // The first page would also list all files that differ.
    let question = format!("/compare/HEAD...{}?per_page=1&page=2", encoded(at));
    let compared = ask(fetch, link, &question)?.ok_or_else(|| missing(link))?;
    match text(&compared, "status").as_deref() {
        // What it has in common with the branch is then the commit itself.
        Some("behind" | "identical") => {
            let own = compared.get("merge_base_commit").cloned();
            own.ok_or_else(|| ODD.to_owned())
        }
        Some("ahead" | "diverged") => Err(format!(
            "The commit {at} isn't part of the repo's default branch, so it may be somebody else's"
        )),
        _ => Err(ODD.into()),
    }
}

/// `None` if the repo has no such commit.
fn commit(fetch: &dyn Fetch, link: &Link, at: &str) -> Result<Option<Value>, String> {
    ask(fetch, link, &format!("/commits/{at}?per_page=1"))
}

/// GitHub's own number of the repo. It stays when the repo is renamed, and no other repo gets it.
pub fn repo_id(fetch: &dyn Fetch, link: &Link) -> Result<u64, String> {
    let repo = ask(fetch, link, "")?.ok_or_else(|| missing(link))?;
    let id = repo.get("id").and_then(Value::as_u64);
    id.ok_or_else(|| ODD.to_owned())
}

const ODD: &str = "GitHub gave an answer that Sysbeat doesn't know";

fn missing(link: &Link) -> String {
    match &link.at {
        Some(at) => format!("GitHub has no public repo there with a branch, tag or commit {at}"),
        None => "GitHub has no public repo there".into(),
    }
}

/// Of a tag or a branch (`heads`), so that the name can't mean anything else. Its slashes are spelled
/// out, as all of it is one part of the address.
fn full_ref(kind: &str, name: &str) -> String {
    format!("{kind}%2F{}", encoded(name).replace('/', "%2F"))
}

/// What git allows, roughly.
fn is_tag(tag: &str) -> bool {
    let odd = |c: char| c.is_control() || c.is_whitespace();
    (1..=200).contains(&tag.len()) && !tag.contains(odd) && !tag.contains("..")
}

pub fn is_hash(hash: &str) -> bool {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    hash.len() == 40 && hash.bytes().all(hex)
}

/// "2026-12-30" of "2026-12-30T10:00:00Z".
fn day(date: &str) -> Option<String> {
    let day = date.get(..10)?;
    let fits = |(i, b): (usize, u8)| match i {
        4 | 7 => b == b'-',
        _ => b.is_ascii_digit(),
    };
    day.bytes().enumerate().all(fits).then(|| day.to_owned())
}

/// `None` if there is no such thing.
fn ask(fetch: &dyn Fetch, link: &Link, rest: &str) -> Result<Option<Value>, String> {
    let (status, body) = fetch.ask(&link.api(rest))?;
    match status {
        200 => {
            let json = rune_json::parse_owned(&body).ok();
            let json = json.filter(|json| json.as_object().is_some());
            json.ok_or_else(|| ODD.to_owned()).map(Some)
        }
        // The second is for an unknown branch or tag.
        404 | 422 => Ok(None),
        409 => Err("That repo is empty".into()),
        403 | 429 => Err("GitHub takes no more questions for now. Try again in an hour".into()),
        _ => Err(format!("GitHub gave an error ({status})")),
    }
}

fn text(json: &Value, key: &str) -> Option<String> {
    json.get(key)?.as_str().map(str::to_owned)
}

/// The files of the plugin in the tree `hash`, all of which can be taken.
pub fn files(fetch: &dyn Fetch, link: &Link, hash: &str) -> Result<Vec<Entry>, String> {
    let tree = ask(fetch, link, &format!("/git/trees/{hash}?recursive=1"))?;
    let tree = tree.ok_or_else(|| missing(link))?;
    if tree.get("truncated").and_then(Value::as_bool) != Some(false) {
        return Err("That repo is too large".into());
    }
    let all = tree.get("tree").and_then(Value::as_array).ok_or(ODD)?;
    let start = link.in_repo("");
    let mut files = Vec::new();
    for json in all {
        let path = json.get("path").and_then(Value::as_str).ok_or(ODD)?;
        if let Some(path) = path.strip_prefix(start.as_str()) {
            files.extend(entry(path, json)?);
        }
        if files.len() > MOST_FILES {
            return Err(format!("It has more than {MOST_FILES} files"));
        }
    }
    if files.iter().map(|f| f.size).sum::<u64>() > LARGEST_SUM {
        return Err("It is larger than 10 MB in all".into());
    }
    if let Some(path) = clash(files.iter().map(|f| f.path.as_str())) {
        let path = shown(path, SHOWN);
        return Err(format!("It has two files or folders named {path}"));
    }
    has_plugin(&files, link)?;
    Ok(files)
}

/// `None` for a folder. Files name the folders they are in.
fn entry(path: &str, json: &Value) -> Result<Option<Entry>, String> {
    let shown = shown(path, SHOWN);
    let of = |key: &str| json.get(key).and_then(Value::as_str);
    let runs = match (of("type"), of("mode")) {
        (Some("tree"), Some("040000")) => return Ok(None),
        (Some("blob"), Some("100644")) => false,
        (Some("blob"), Some("100755")) => true,
        (Some("blob"), Some("120000")) => {
            return Err(format!("It has a link to another file, {shown}"));
        }
        (Some("commit"), _) => return Err(format!("It has another repo inside, {shown}")),
        _ => return Err(ODD.into()),
    };
    if !is_safe(path) {
        return Err(format!(
            "It has a file with a name that can't be used, {shown}"
        ));
    }
    if acts_when_seen(path) {
        return Err(format!(
            "It has a file that can act when its folder is opened, {shown}"
        ));
    }
    let size = json.get("size").and_then(Value::as_u64).ok_or(ODD)?;
    if size > LARGEST {
        return Err(format!("It has a file larger than 5 MB, {shown}"));
    }
    Ok(Some(Entry {
        path: path.to_owned(),
        size,
        runs,
    }))
}

fn has_plugin(files: &[Entry], link: &Link) -> Result<(), String> {
    let has = |name: &str| files.iter().any(|f| f.path == name);
    if has(FILE) {
        return Ok(());
    }
    if files.is_empty() && !link.folder.is_empty() {
        return Err("That repo has no such folder".into());
    }
    if has(OLD_FILE) {
        return Err(format!("Its {OLD_FILE} has to be renamed to {FILE}"));
    }
    let mut deeper = files
        .iter()
        .filter_map(|f| f.path.strip_suffix(FILE)?.strip_suffix('/'));
    Err(match deeper.next() {
        Some(folder) => {
            let folder = shown(folder, SHOWN);
            format!("It has no {FILE}. Link to the plugin's folder, such as {folder}")
        }
        None => format!("It has no {FILE}, so it isn't a plugin"),
    })
}
