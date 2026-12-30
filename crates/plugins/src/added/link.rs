//! A link to a plugin on GitHub, checked, so that every address can be built from its parts.

use std::fmt;

use super::paths::{encoded, is_safe};

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub owner: String,
    pub repo: String,
    /// The branch, tag or commit that it names.
    pub at: Option<String>,
    /// Of the plugin in the repo. Empty for the whole repo.
    pub folder: String,
}

const EXPECTED: &str = "That isn't a link to a plugin. Use one like github.com/owner/repo";

impl Link {
    /// `github.com/owner/repo`, and `/tree/<branch or tag>/<folder>` after it.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let text = text.strip_prefix("https://").unwrap_or(text);
        let text = text.strip_prefix("www.").unwrap_or(text);
        let path = text.strip_prefix("github.com/").ok_or(EXPECTED)?;
        let path = path.strip_suffix('/').unwrap_or(path);
        let mut parts = path.splitn(5, '/');
        let mut next = || parts.next().unwrap_or_default();
        let [owner, repo, tree, at, folder] = [next(), next(), next(), next(), next()];
        let repo = repo.strip_suffix(".git").unwrap_or(repo);
        if !is_owner(owner) || !is_repo(repo) {
            return Err(EXPECTED.into());
        }
        let at = match (tree, at) {
            ("", "") => None,
            ("tree", at) if is_ref(at) => Some(at.to_owned()),
            _ => return Err(EXPECTED.into()),
        };
        // As a browser copies it.
        let folder = folder.replace("%20", " ");
        if !folder.is_empty() && !is_safe(&folder) || path.ends_with('/') {
            return Err(EXPECTED.into());
        }
        Ok(Self {
            owner: owner.to_owned(),
            repo: repo.to_owned(),
            at,
            folder,
        })
    }

    /// Whether both are the same plugin, in whatever version.
    pub fn is_same(&self, other: &Self) -> bool {
        self.owner.eq_ignore_ascii_case(&other.owner)
            && self.repo.eq_ignore_ascii_case(&other.repo)
            && self.folder == other.folder
    }
}

/// As `parse` reads it.
impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "github.com/{}/{}", self.owner, self.repo)?;
        if let Some(at) = &self.at {
            write!(f, "/tree/{at}")?;
        }
        if !self.folder.is_empty() {
            write!(f, "/{}", self.folder.replace(' ', "%20"))?;
        }
        Ok(())
    }
}

fn is_owner(owner: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    (1..=39).contains(&owner.len()) && owner.chars().all(plain) && !owner.starts_with('-')
}

fn is_repo(repo: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    (1..=100).contains(&repo.len()) && repo.chars().all(plain) && repo != "." && repo != ".."
}

/// Without a slash, as nothing tells where such a branch would end and the folder begin.
fn is_ref(at: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.+@=".contains(c);
    (1..=100).contains(&at.len()) && at.chars().all(plain) && !at.contains("..") && at != "."
}

impl Link {
    /// An address of GitHub's API: the repo's own, and `rest` after it.
    pub(super) fn api(&self, rest: &str) -> String {
        let (owner, repo) = (&self.owner, &self.repo);
        format!("https://api.github.com/repos/{owner}/{repo}{rest}")
    }

    /// The address of one file of the plugin at `commit`.
    pub(super) fn raw(&self, commit: &str, file: &str) -> String {
        let (owner, repo) = (&self.owner, &self.repo);
        let path = encoded(&self.in_repo(file));
        format!("https://raw.githubusercontent.com/{owner}/{repo}/{commit}/{path}")
    }

    /// The path in the repo of a path in the plugin.
    pub(super) fn in_repo(&self, path: &str) -> String {
        if self.folder.is_empty() {
            return path.to_owned();
        }
        format!("{}/{path}", self.folder)
    }
}
