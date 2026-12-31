//! Plugins added by their link on GitHub. Where one is from, its version and the hashes of its files
//! are kept in the app's settings and never in its folder, which could claim anything.
//!
//! Adding one downloads it and runs nothing. GitHub is only asked when the user presses a button.

mod curl;
mod files;
mod github;
mod link;
mod paths;
mod place;
mod swap;

use std::collections::BTreeMap;
use std::path::Path;

use rune_json::Value;

use crate::manifest::is_id;
use crate::text::shown;
use files::{Files, State};
use paths::encoded;

pub(crate) use files::no_link_to;
pub(crate) use paths::is_safe;

pub use curl::{Curl, download_files};
pub use github::Fetch;
pub use link::Link;
pub use place::{Answer, Ready, Request, download, folder_name, remove, tidy};
pub use swap::{rename, when_free};

/// By the names of their folders.
pub type Records = BTreeMap<String, Added>;

/// Of a release's name, in characters, to leave room for the hash beside it.
const TAG: usize = 12;
/// Of a commit's hash, as GitHub shows it.
const SHORT: usize = 7;

/// Which commit of a repo.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    /// The whole hash, as a tag can be moved.
    pub commit: String,
    /// Of the release, or the one that the link names.
    pub tag: Option<String>,
    /// Of the commit, as in "2026-12-30".
    pub date: String,
}

/// Where a plugin is from.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub link: Link,
    /// GitHub's number of the repo, as anybody can take a name that was given up. `None` if it was
    /// saved without one.
    repo_id: Option<u64>,
    pub version: Version,
    /// Tells two downloads of the same version apart, so that what was allowed for one isn't for
    /// the next.
    nonce: String,
    files: Files,
}

impl Added {
    /// "v1.2 (3f2a91c)", or without a release "3f2a91c (2026-12-30)".
    pub fn version(&self) -> String {
        let hash = &self.version.commit[..SHORT];
        let tag = self.version.tag.as_deref().map(|tag| shown(tag, TAG + 1));
        match tag.filter(|tag| !tag.is_empty()) {
            Some(tag) if tag.chars().count() > TAG => {
                format!("{}… ({hash})", shown(&tag, TAG - 1))
            }
            Some(tag) => format!("{tag} ({hash})"),
            None => format!("{hash} ({})", self.version.date),
        }
    }

    /// The page on GitHub with exactly this version.
    pub fn code(&self) -> String {
        let Link {
            owner,
            repo,
            folder,
            ..
        } = &self.link;
        let commit = &self.version.commit;
        let page = format!("https://github.com/{owner}/{repo}/tree/{commit}");
        if folder.is_empty() {
            return page;
        }
        format!("{page}/{}", encoded(folder))
    }

    /// What stands for this version and the files as they are in `folder` now, and whether they
    /// are still the downloaded ones. Files that weren't downloaded don't count.
    pub fn stamp(&self, folder: &Path) -> (String, bool) {
        let now: Vec<(&str, State)> = self.files.states(folder);
        let changed = !self.files.are(&now);
        let mut all = format!("{}\n{}\n", self.version.commit, self.nonce);
        for (path, state) in now {
            all.push_str(&format!("{path}\n{}\n", state.spelled()));
        }
        (files::hash(all.as_bytes()), changed)
    }

    fn read(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key)?.as_str().map(str::to_owned);
        Some(Self {
            link: Link::parse(&text("link")?).ok()?,
            repo_id: match value.get("repo_id") {
                Some(id) => Some(id.as_u64()?),
                None => None,
            },
            version: Version {
                commit: text("commit").filter(|c| github::is_hash(c))?,
                tag: text("tag"),
                date: text("date")?,
            },
            nonce: text("id")?,
            files: Files::read(value.get("files")?)?,
        })
    }

    fn write(&self) -> Value {
        let mut fields = vec![
            ("link", self.link.to_string().into()),
            ("commit", self.version.commit.as_str().into()),
            ("date", self.version.date.as_str().into()),
            ("id", self.nonce.as_str().into()),
            ("files", self.files.write()),
        ];
        if let Some(tag) = &self.version.tag {
            fields.push(("tag", tag.as_str().into()));
        }
        if let Some(id) = self.repo_id {
            fields.push(("repo_id", id.into()));
        }
        object(
            fields
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value)),
        )
    }
}

fn object(fields: impl Iterator<Item = (String, Value)>) -> Value {
    Value::Object(fields.collect())
}

/// What the settings keep of all of them. An entry that is unusable is left out, and its plugin is
/// then one that was put into the folder by hand.
pub fn records(saved: &Value) -> Records {
    let entries = saved.as_object().unwrap_or_default().iter();
    let entries = entries.filter(|(name, _)| is_id(name));
    entries
        .filter_map(|(name, added)| Some((name.clone(), Added::read(added)?)))
        .collect()
}

/// What [`records`] reads.
pub fn records_json(records: &Records) -> Value {
    let entries = records.iter();
    object(entries.map(|(name, added)| (name.clone(), added.write())))
}

#[cfg(test)]
pub(crate) mod tests;
