//! What commands said last, kept for as long as the app runs. A meter is dropped soon after nothing
//! needs it, and without this the next one would run its command again at once, however long its
//! interval: a service behind it could refuse so many requests.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use crate::manifest::Manifest;
use crate::output::Output;
use crate::{tools, usage};

/// A failure is tried again after this at the latest, however long the interval, and at the
/// earliest after `Manifest::retry_after`.
const FAILURE_WAIT: Duration = Duration::from_secs(15 * 60);

/// A line of output, or why there is none.
pub type News = Result<String, String>;
/// What a command got of its options.
pub type Variables = Vec<(String, String)>;

struct Run {
    folder: PathBuf,
    /// Another version of the plugin says something else.
    stamp: Option<String>,
    command: Vec<String>,
    /// The variables of its options.
    options: Variables,
    /// Not an `Instant`, which stands still while the computer sleeps.
    at: SystemTime,
    news: News,
}

static RECENT: Mutex<Vec<Run>> = Mutex::new(Vec::new());

fn recent() -> MutexGuard<'static, Vec<Run>> {
    RECENT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The app's own usage commands ask the same account from any folder, so also from the one that
/// "Customize" makes. Only an account given as a relative path is another one in each folder.
fn same(run: &Run, manifest: &Manifest) -> bool {
    let account = manifest.command.get(3);
    let fixed = account.is_none_or(|path| tools::home_path(path).is_absolute());
    let anywhere = manifest.is_usage() && fixed;
    run.command == manifest.command
        && (anywhere || run.folder == manifest.folder && run.stamp == manifest.stamp)
}

/// How long after a run that said `news` the next one is due.
pub fn wait(manifest: &Manifest, news: &News, every: Duration) -> Duration {
    let failed = match news {
        Ok(line) => {
            Output::parse(line, &manifest.bars).is_err()
                || manifest.is_usage() && usage::has_failed(line)
        }
        Err(_) => true,
    };
    if failed {
        every.min(FAILURE_WAIT).max(manifest.retry_after())
    } else {
        every
    }
}

/// Takes what a command that ended said last.
pub fn remember(manifest: &Manifest, options: &Variables, news: News) {
    let mut recent = recent();
    recent.retain(|run| !same(run, manifest));
    recent.push(Run {
        folder: manifest.folder.clone(),
        stamp: manifest.stamp.clone(),
        command: manifest.command.clone(),
        options: options.clone(),
        at: SystemTime::now(),
        news,
    });
}

/// What the same command said, while it isn't due again, how long until it is, and when that was.
/// With other options only the least time between two runs holds.
pub fn recall(
    manifest: &Manifest,
    (options, every): (&Variables, Duration),
) -> Option<(News, Duration, SystemTime)> {
    let recent = recent();
    let run = recent.iter().find(|run| same(run, manifest))?;
    let wait = if run.options == *options {
        wait(manifest, &run.news, every)
    } else {
        manifest.floor()
    };
    // A clock that was set back counts as due.
    let left = wait.checked_sub(run.at.elapsed().ok()?)?;
    (!left.is_zero()).then(|| (run.news.clone(), left, run.at))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn parse(command: &str) -> Manifest {
        let json = format!(r#"{{"name": "A", "command": {command}}}"#);
        Manifest::parse(Path::new("/own/a"), &json)
            .unwrap()
            .remove(0)
    }

    #[test]
    fn a_failed_check_of_claude_waits_15_minutes_whatever_is_chosen() {
        let minutes = |m: u64| Duration::from_secs(m * 60);
        let failed = rune_json::to_string(&usage::failure("refused".into()));
        let failed: News = Ok(failed.unwrap());
        let waits = |tool| {
            let manifest = parse(&format!(r#"["sysbeat", "usage", "{tool}"]"#));
            [5, 15, 60].map(|every| wait(&manifest, &failed, minutes(every)))
        };
        assert_eq!(waits("claude"), [minutes(15); 3]);
        assert_eq!(waits("codex"), [minutes(5), minutes(15), minutes(15)]);
        let claude = parse(r#"["sysbeat", "usage", "claude"]"#);
        let fine: News = Ok("{}".into());
        assert_eq!(wait(&claude, &fine, minutes(5)), minutes(5));
        let other = parse(r#"["./run.sh"]"#);
        assert_eq!(
            wait(&other, &failed, minutes(60)),
            minutes(60),
            "its own key"
        );
        assert_eq!(claude.floor(), minutes(5), "after a change of options");
    }

    #[test]
    fn only_the_app_s_own_usage_is_the_same_from_another_folder() {
        for (command, same) in [
            (r#"["sysbeat", "usage", "codex", "~/copy-test"]"#, true),
            (r#"["sysbeat", "usage", "codex", "copy-test"]"#, false),
            (r#"["./run.sh", "copy-test"]"#, false),
        ] {
            let json = format!(r#"{{"name": "A", "command": {command}}}"#);
            let from = |folder| Manifest::parse(Path::new(folder), &json).unwrap().remove(0);
            let (bundled, copy) = (from("/bundled/a"), from("/own/a"));
            remember(&bundled, &Vec::new(), Ok("{}".into()));
            let recalled = |manifest| recall(manifest, (&Vec::new(), Duration::from_secs(600)));
            assert!(recalled(&bundled).is_some());
            assert_eq!(recalled(&copy).is_some(), same, "{command}");
        }
    }
}
