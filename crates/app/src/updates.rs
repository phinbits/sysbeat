//! Looking for a newer Sysbeat and installing it. The network and the disk are used on a thread of
//! their own, and only after the popup was opened or a button pressed.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::rune_json::Value;
use rune::{AppHandle, Tx};
use sysbeat_update::{Failed, Release};

use crate::popup::Popup;
use crate::saved::{get, keep};

// Beside the settings, not one of them, so that no profile has them. A module's values have its key
// before the underscore, and no module's key is "check", "last" or "found".
const CHECK: &str = "check_updates";
const CHECKED: &str = "last_update_check";
/// The version that the last look found, to offer it again after a restart.
const FOUND: &str = "found_update";
/// Between two looks of its own.
const PAUSE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    /// Not looked yet, or a newer one was found.
    #[default]
    Idle,
    Looking,
    UpToDate,
    Unchecked,
    Installing,
    NotInstalled,
    Elsewhere,
}

/// What runs on a thread of its own.
pub enum Task {
    Look,
    /// Whatever is newest then, by a list that is read and checked for it.
    Install,
}

pub struct Updates {
    pub phase: Phase,
    /// The version of the newest one found, if it is newer than this one.
    pub newer: Option<String>,
    run: Box<dyn Fn(Task) + Send>,
}

impl Updates {
    pub fn new(run: impl Fn(Task) + Send + 'static) -> Self {
        Self {
            phase: Phase::Idle,
            newer: None,
            run: Box::new(run),
        }
    }

    /// `None` for a build that can't check what it downloads.
    pub fn built_in(popup: AppHandle<Popup>) -> Option<Self> {
        sysbeat_update::certificate()?;
        Some(Self::new(move |task| start(task, popup.clone())))
    }
}

fn start(task: Task, popup: AppHandle<Popup>) {
    std::thread::spawn(move || match task {
        Task::Look => {
            let found = sysbeat_update::check();
            let found = found.map(|release| release.map(|release| release.version));
            popup.update(move |popup, _| popup.looked(found));
        }
        Task::Install => {
            let done = newest().and_then(|release| sysbeat_update::install(&release));
            popup.update(move |popup, tx| popup.installed(done, tx));
        }
    });
}

fn newest() -> Result<Release, Failed> {
    let found = sysbeat_update::check()?;
    found.ok_or_else(|| "There is no newer version any more".to_owned().into())
}

impl Popup {
    /// Takes them on, with what was found before the app was last closed.
    pub fn use_updates(&mut self, mut updates: Updates) {
        let found = self.profiles.prefs.get::<Value>(FOUND);
        let found = found.and_then(|version| version.as_str().map(str::to_owned));
        updates.newer = found.filter(|version| sysbeat_update::is_newer(version));
        self.updates = Some(updates);
    }

    fn keep_found(&mut self) {
        let newer = self.updates.as_ref().and_then(|u| u.newer.as_deref());
        let found = (FOUND, newer.map_or(Value::Null, Value::from));
        if let Err(error) = keep(&mut self.profiles.prefs, found, Value::Null) {
            eprintln!("sysbeat: update: {error}");
        }
    }

    pub fn checks_for_updates(&self) -> bool {
        let saved = self
            .profiles
            .prefs
            .get(CHECK)
            .map(|v| (CHECK.to_owned(), v));
        get(&saved.into_iter().collect(), CHECK).unwrap_or(true)
    }

    pub fn flip_update_checks(&mut self) {
        let on = !self.checks_for_updates();
        let kept = keep(&mut self.profiles.prefs, (CHECK, on.into()), true.into());
        self.save_error = kept.err().map(|e| format!("Not saved: {e}"));
    }

    /// Looks if that is wanted and the last try was over a day before `now`.
    pub fn look_if_due(&mut self, now: SystemTime) {
        let last = self.profiles.prefs.get::<Value>(CHECKED);
        let last = last.and_then(|at| at.as_u64());
        let due = last.is_none_or(|last| {
            let since = seconds(now).checked_sub(last);
            // A time ahead of the clock says nothing.
            since.is_none_or(|since| since > PAUSE.as_secs())
        });
        if due && self.checks_for_updates() {
            self.look_for_update(now);
        }
    }

    pub fn look_for_update(&mut self, now: SystemTime) {
        let Some(updates) = &mut self.updates else {
            return;
        };
        if matches!(updates.phase, Phase::Looking | Phase::Installing) {
            return;
        }
        updates.phase = Phase::Looking;
        (updates.run)(Task::Look);
        let at = (CHECKED, seconds(now).into());
        if let Err(error) = keep(&mut self.profiles.prefs, at, 0u64.into()) {
            eprintln!("sysbeat: update: {error}");
        }
    }

    /// A failed look keeps what an earlier one found. One that ends during an install changes
    /// nothing, as the phase is what keeps a second install from starting. One that ends after a
    /// failed install leaves what that says, and may only renew the version.
    pub fn looked(&mut self, found: Result<Option<String>, String>) {
        let Some(updates) = &mut self.updates else {
            return;
        };
        if updates.phase == Phase::Installing {
            return;
        }
        let failed = matches!(updates.phase, Phase::NotInstalled | Phase::Elsewhere);
        match found {
            Ok(newer) if failed => updates.newer = newer.or_else(|| updates.newer.take()),
            Ok(newer) => {
                updates.phase = if newer.is_some() {
                    Phase::Idle
                } else {
                    Phase::UpToDate
                };
                updates.newer = newer;
            }
            Err(why) => {
                eprintln!("sysbeat: update: {why}");
                if !failed {
                    updates.phase = Phase::Unchecked;
                }
            }
        }
        self.keep_found();
    }

    pub fn install_update(&mut self) {
        let Some(updates) = &mut self.updates else {
            return;
        };
        if updates.newer.is_some() && updates.phase != Phase::Installing {
            updates.phase = Phase::Installing;
            (updates.run)(Task::Install);
        }
    }

    /// After an install that went well the new version waits for this one to end.
    fn installed(&mut self, done: Result<(), Failed>, tx: &mut Tx) {
        let phase = match done {
            Ok(()) => return self.quit(),
            Err(Failed::Elsewhere) => {
                self.open_releases(tx);
                Phase::Elsewhere
            }
            Err(Failed::Broken(why) | Failed::Stranded(why)) => {
                eprintln!("sysbeat: update: {why}");
                Phase::NotInstalled
            }
        };
        if let Some(updates) = &mut self.updates {
            updates.phase = phase;
        }
    }

    pub fn open_releases(&mut self, tx: &mut Tx) {
        if let Err(error) = tx.open_url(sysbeat_update::RELEASES) {
            self.save_error = Some(format!("Can't open the page: {error}"));
        }
    }
}

fn seconds(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |at| at.as_secs())
}

#[cfg(test)]
mod tests;
