use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;
use crate::{Found, all};

mod github;
mod placing;

const COMMIT: &str = "3f2a91c0000000000000000000000000000000aa";
const LATER: &str = "bbbbbbb0000000000000000000000000000000bb";
/// One that only a fork has.
const FORK: &str = "dddddddddddddddddddddddddddddddddddddddd";
const TREE: &str = "cccccccccccccccccccccccccccccccccccccccc";
const PLUGIN: &str = r#"{"name": "Router", "command": ["./usage.sh"]}"#;

/// GitHub with one repo, whose files all commits have.
struct Fake {
    commit: Cell<&'static str>,
    tag: Option<&'static str>,
    repo_id: Cell<u64>,
    /// Each file's path, mode and text.
    files: RefCell<Vec<(String, &'static str, String)>>,
    truncated: bool,
    /// What a file has when it arrives, by its number.
    broken: Option<(usize, &'static str)>,
    asked: RefCell<Vec<String>>,
}

impl Fake {
    fn new(files: &[(&str, &str)]) -> Self {
        let files = files.iter().map(|(path, text)| {
            let mode = if path.ends_with(".sh") {
                "100755"
            } else {
                "100644"
            };
            ((*path).to_owned(), mode, (*text).to_owned())
        });
        Self {
            commit: Cell::new(COMMIT),
            tag: Some("v1.2"),
            repo_id: Cell::new(7),
            files: RefCell::new(files.collect()),
            truncated: false,
            broken: None,
            asked: RefCell::default(),
        }
    }

    fn release(&self, commit: &'static str, files: &[(&str, &str)]) {
        self.commit.set(commit);
        *self.files.borrow_mut() = Self::new(files).files.into_inner();
    }

    fn tree(&self) -> String {
        let files = self.files.borrow();
        let entries = files.iter().map(|(path, mode, text)| {
            let kind = match *mode {
                "160000" => "commit",
                "040000" => "tree",
                _ => "blob",
            };
            let path = rune_json::to_string(&Value::from(path.as_str())).unwrap();
            let size = text.len();
            format!(r#"{{"path": {path}, "mode": "{mode}", "type": "{kind}", "size": {size}}}"#)
        });
        let entries = entries.collect::<Vec<_>>().join(",");
        format!(
            r#"{{"tree": [{entries}], "truncated": {}}}"#,
            self.truncated
        )
    }
}

impl Fetch for Fake {
    fn ask(&self, url: &str) -> Result<(u16, String), String> {
        self.asked.borrow_mut().push(url.to_owned());
        let rest = url.strip_prefix("https://api.github.com/repos/").unwrap();
        let rest = rest.splitn(3, '/').nth(2).unwrap_or_default();
        let commit = || {
            let commit = self.commit.get();
            format!(
                r#"{{"sha": "{commit}", "commit": {{"tree": {{"sha": "{TREE}"}},
                    "committer": {{"date": "2026-12-30T10:00:00Z"}}}}}}"#
            )
        };
        let tag = self
            .tag
            .map(|tag| format!("commits/tags%2F{tag}?per_page=1"));
        if let Some(at) = rest.strip_prefix("compare/HEAD...") {
            let at = at.strip_suffix("?per_page=1&page=2").unwrap();
            let status = match at {
                FORK => "diverged",
                at if at.len() >= 7 && self.commit.get().starts_with(at) => "identical",
                _ => return Ok((404, "{}".into())),
            };
            let base = commit();
            let json = format!(r#"{{"status": "{status}", "merge_base_commit": {base}}}"#);
            return Ok((200, json));
        }
        Ok(match (rest, self.tag) {
            ("", _) => (200, format!(r#"{{"id": {}}}"#, self.repo_id.get())),
            ("releases/latest", Some(tag)) => (200, format!(r#"{{"tag_name": "{tag}"}}"#)),
            ("releases/latest", None) => (404, "{}".into()),
            (rest, _) if tag.as_deref() == Some(rest) => (200, commit()),
            ("commits/HEAD?per_page=1" | "commits/heads%2Fmain?per_page=1", _) => (200, commit()),
            (rest, _) if rest.starts_with("commits/") => (422, "{}".into()),
            (rest, _) if rest.starts_with("git/trees/") => (200, self.tree()),
            other => panic!("{other:?}"),
        })
    }

    fn download(&self, urls: &[String], folder: &Path) -> Result<(), String> {
        for (number, url) in urls.iter().enumerate() {
            let files = self.files.borrow();
            let commit = self.commit.get();
            let file = files
                .iter()
                .find(|(path, ..)| url.ends_with(&format!("/{commit}/{}", encoded(path))));
            let text = match self.broken {
                Some((broken, text)) if broken == number => text,
                _ => &file.unwrap().2,
            };
            std::fs::write(folder.join(number.to_string()), text).unwrap();
        }
        Ok(())
    }
}

/// A plugins folder of its own for one test, in a folder of its own.
pub(crate) struct Place(PathBuf);

impl Place {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("sysbeat-added-{}-{count}", std::process::id());
        let root = std::env::temp_dir().join(name);
        std::fs::create_dir_all(root.join("plugins")).unwrap();
        Self(root)
    }

    fn plugins(&self) -> PathBuf {
        self.0.join("plugins")
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.plugins().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn text(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.plugins().join(path)).ok()
    }

    /// Everything there is, also beside the plugins folder.
    fn listed(&self) -> Vec<String> {
        fn list(folder: &Path, start: &Path, all: &mut Vec<String>) {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if entry.file_type().unwrap().is_dir() {
                    list(&path, start, all);
                }
                let path = path.strip_prefix(start).unwrap();
                all.push(path.to_string_lossy().replace('\\', "/"));
            }
        }
        let mut all = Vec::new();
        list(&self.0, &self.0, &mut all);
        all.sort();
        all
    }

    fn request(&self, link: &str, records: &Records) -> Request {
        let link = Link::parse(link).unwrap();
        Request {
            name: folder_name(&self.plugins(), &link, records).unwrap(),
            link,
            known: None,
        }
    }

    /// Adds the whole repo, as the app does.
    fn add(&self, fake: &Fake, records: &mut Records) -> Result<String, String> {
        let request = self.request("github.com/alice/router", records);
        let Answer::Ready(ready) = download(fake, &self.plugins(), &request)? else {
            panic!("it can't be known");
        };
        records.insert(request.name.clone(), ready.added().clone());
        ready.add_to(&self.plugins())?;
        Ok(request.name)
    }

    fn update(&self, fake: &Fake, records: &mut Records) -> Result<bool, String> {
        let old = records[NAME].clone();
        let request = Request {
            link: old.link.clone(),
            name: NAME.to_owned(),
            known: Some(old.clone()),
        };
        let Answer::Ready(ready) = download(fake, &self.plugins(), &request)? else {
            return Ok(false);
        };
        ready.replace(&self.plugins(), &old)?;
        records.insert(NAME.to_owned(), ready.added().clone());
        Ok(true)
    }

    fn find(&self, records: &Records) -> Found {
        let mut found = all(&self.plugins(), records);
        found.modules.retain(|m| m.customize.is_none());
        found
    }

    fn approval(&self, records: &Records) -> &'static str {
        self.find(records).modules[0].allowed().unwrap()
    }
}

const NAME: &str = "alice-router";

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn links_are_read_and_all_others_refused() {
    let read = |link: &str| Link::parse(link).map(|link| link.to_string());
    for (link, same) in [
        ("github.com/alice/router", "github.com/alice/router"),
        (
            " https://github.com/alice/router/ ",
            "github.com/alice/router",
        ),
        (
            "https://www.github.com/alice/a.b.git",
            "github.com/alice/a.b",
        ),
        ("github.com/a/b/tree/v1.2", "github.com/a/b/tree/v1.2"),
        (
            "https://github.com/a/b/tree/main/plugins/my%20router/",
            "github.com/a/b/tree/main/plugins/my%20router",
        ),
    ] {
        assert_eq!(read(link).as_deref(), Ok(same), "{link}");
        assert_eq!(read(same).as_deref(), Ok(same), "{same}");
    }
    let folder = Link::parse("github.com/a/b/tree/main/x/y").unwrap();
    assert_eq!(
        (folder.at.as_deref(), folder.folder.as_str()),
        (Some("main"), "x/y")
    );
    for bad in [
        "",
        "alice/router",
        "http://github.com/a/b",
        "https://gitlab.com/a/b",
        "https://github.com.evil.com/a/b",
        "https://user@github.com/a/b",
        "github.com/a",
        "github.com/a/..",
        "github.com/../b",
        "github.com/-o/b",
        "github.com/a/b/blob/main/x",
        "github.com/a/b/tree",
        "github.com/a/b/tree/../x",
        "github.com/a/b/tree/main/../../x",
        "github.com/a/b/tree/main//x",
        "github.com/a/b/tree/main/x\\y",
        "github.com/a/b?tab=readme",
        "github.com/a/b#x",
        "github.com/a/b\"\noutput = \"x",
        "github.com/a/b c",
        "git@github.com:a/b.git",
    ] {
        assert!(Link::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_version_is_the_tag_or_the_date_beside_the_short_hash() {
    let version = |tag: Option<&str>| {
        let added = Added {
            link: Link::parse("github.com/alice/router/tree/main/my%20router").unwrap(),
            repo_id: None,
            version: Version {
                commit: COMMIT.to_owned(),
                tag: tag.map(str::to_owned),
                date: "2026-12-30".to_owned(),
            },
            nonce: String::new(),
            files: Files::default(),
        };
        assert_eq!(
            added.code(),
            format!("https://github.com/alice/router/tree/{COMMIT}/my%20router")
        );
        added.version()
    };
    assert_eq!(version(Some("v1.2")), "v1.2 (3f2a91c)");
    assert_eq!(version(None), "3f2a91c (2026-12-30)");
    assert_eq!(version(Some("\u{202e}v1")), "v1 (3f2a91c)", "hides nothing");
    assert_eq!(version(Some("\u{202e}")), "3f2a91c (2026-12-30)");
    let long = version(Some("a-very-long-release-name"));
    assert_eq!(long, "a-very-long… (3f2a91c)");
}

#[test]
fn records_read_back_and_unusable_ones_are_left_out() {
    let place = Place::new();
    let mut records = Records::new();
    place
        .add(&Fake::new(&[("sysbeat.json", PLUGIN)]), &mut records)
        .unwrap();
    assert_eq!(super::records(&records_json(&records)), records);
    for (from, to) in [
        (r#""alice-router""#, r#""../x""#),
        ("sysbeat.json", "../sysbeat.json"),
        (COMMIT, "main"),
        ("github.com", "example.com"),
        (r#""repo_id":7"#, r#""repo_id":"x""#),
    ] {
        let saved = rune_json::to_string(&records_json(&records)).unwrap();
        assert!(saved.contains(from), "{saved}");
        let saved = rune_json::parse_owned(&saved.replace(from, to)).unwrap();
        assert!(super::records(&saved).is_empty(), "{to}");
    }
}
