use std::sync::{Arc, Mutex};

use rune::prefs::Prefs;
use rune::{Env, Runtime};
use sysbeat_core::Module;

use super::*;
use crate::monitor::Monitor;
use crate::popup::{WIDTH, view};
use crate::popup_app;
use crate::profiles::Profiles;
use crate::settings::Settings;

/// A popup whose tasks are only noted.
fn popup() -> (Popup, Arc<Mutex<Vec<&'static str>>>) {
    let monitor = Monitor::new(Settings::new(&Module::BUILT_IN));
    let profiles = || Profiles::load(Prefs::memory(), &Module::BUILT_IN);
    let handle = popup_app(monitor.clone(), (profiles(), Vec::new())).handle();
    let mut popup = Popup::new(monitor, (profiles(), Vec::new()), handle);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let noted = asked.clone();
    popup.updates = Some(Updates::new(move |task| {
        noted.lock().unwrap().push(match task {
            Task::Look => "look",
            Task::Install => "install",
        });
    }));
    (popup, asked)
}

fn phase(popup: &Popup) -> Phase {
    popup.updates.as_ref().unwrap().phase
}

fn release() -> String {
    "9.0.0".into()
}

fn newer(popup: &Popup) -> Option<&str> {
    popup.updates.as_ref().unwrap().newer.as_deref()
}

#[test]
fn it_looks_on_its_own_at_most_once_a_day() {
    let (mut popup, asked) = popup();
    let start = UNIX_EPOCH + PAUSE * 100;
    let hour = Duration::from_secs(3600);
    popup.look_if_due(start);
    popup.looked(Ok(None));
    popup.look_if_due(start + hour);
    assert_eq!(*asked.lock().unwrap(), ["look"]);
    popup.look_if_due(start + PAUSE + hour);
    popup.looked(Ok(None));
    // The clock was turned back.
    popup.look_if_due(start);
    assert_eq!(asked.lock().unwrap().len(), 3);
}

#[test]
fn switched_off_it_only_looks_when_asked() {
    let (mut popup, asked) = popup();
    popup.flip_update_checks();
    assert!(!popup.checks_for_updates());
    popup.look_if_due(SystemTime::now());
    assert!(asked.lock().unwrap().is_empty());
    popup.look_for_update(SystemTime::now());
    assert_eq!(*asked.lock().unwrap(), ["look"]);
    popup.flip_update_checks();
    assert!(popup.checks_for_updates());
}

#[test]
fn no_profile_has_the_switch() {
    let (mut popup, _) = popup();
    popup.add_profile();
    popup.flip_update_checks();
    let names = Settings::new(&Module::BUILT_IN).values();
    assert!(!names.contains_key(CHECK) && !names.contains_key(CHECKED));
}

#[test]
fn only_a_found_version_is_installed_and_only_once() {
    let (mut popup, asked) = popup();
    popup.install_update();
    popup.looked(Ok(Some(release())));
    assert_eq!(phase(&popup), Phase::Idle);
    popup.install_update();
    popup.install_update();
    popup.look_for_update(SystemTime::now());
    assert_eq!(*asked.lock().unwrap(), ["install"]);
    assert_eq!(phase(&popup), Phase::Installing);
}

#[test]
fn a_look_that_ends_during_an_install_changes_nothing() {
    let (mut popup, asked) = popup();
    popup.looked(Ok(Some(release())));
    popup.look_for_update(SystemTime::now());
    popup.install_update();
    for found in [Ok(Some(release())), Ok(None), Err("offline".into())] {
        popup.looked(found);
        popup.install_update();
    }
    assert_eq!(*asked.lock().unwrap(), ["look", "install"]);
    assert_eq!(phase(&popup), Phase::Installing);
}

#[test]
fn a_failed_look_keeps_what_was_found() {
    let (mut popup, _) = popup();
    popup.looked(Ok(Some(release())));
    popup.looked(Err("offline".into()));
    assert_eq!(phase(&popup), Phase::Unchecked);
    assert!(popup.updates.as_ref().unwrap().newer.is_some());
    popup.looked(Ok(None));
    assert_eq!(phase(&popup), Phase::UpToDate);
    assert!(popup.updates.as_ref().unwrap().newer.is_none());
}

#[test]
fn a_found_version_is_offered_again_after_a_restart() {
    let (mut popup, _) = popup();
    let restart = |popup: &mut Popup| popup.use_updates(Updates::new(|_| {}));
    popup.looked(Ok(Some(release())));
    restart(&mut popup);
    assert_eq!(newer(&popup), Some("9.0.0"));
    popup.looked(Ok(None));
    restart(&mut popup);
    assert_eq!(newer(&popup), None);
    // By then it runs, or it was never a version.
    for found in [sysbeat_update::VERSION, "0.0.1", "soon"] {
        popup.looked(Ok(Some(found.into())));
        restart(&mut popup);
        assert_eq!(newer(&popup), None, "{found}");
    }
}

#[test]
fn a_look_that_ends_after_a_failed_install_leaves_what_it_says() {
    for failed in [Phase::NotInstalled, Phase::Elsewhere] {
        let (mut popup, _) = popup();
        popup.looked(Ok(Some(release())));
        popup.updates.as_mut().unwrap().phase = failed;
        for found in [Ok(None), Err("offline".into()), Ok(Some("9.1.0".into()))] {
            popup.looked(found);
            assert_eq!(phase(&popup), failed);
        }
        assert_eq!(newer(&popup), Some("9.1.0"));
    }
}

#[test]
fn an_install_ends_the_app_or_says_why_not() {
    let ended = |done: Result<(), Failed>| {
        let (mut popup, _) = popup();
        popup.looked(Ok(Some(release())));
        popup.install_update();
        let quit = Arc::new(Mutex::new(false));
        let noted = quit.clone();
        popup.on_quit(move || *noted.lock().unwrap() = true);
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut runtime = Runtime::new(popup, view, (WIDTH, 900.0), env);
        runtime.update(|popup, tx| popup.installed(done, tx));
        let quit = *quit.lock().unwrap();
        (quit, phase(&runtime.state), runtime.take_url_requests())
    };
    let releases = vec![sysbeat_update::RELEASES.to_owned()];
    assert_eq!(ended(Ok(())), (true, Phase::Installing, Vec::new()));
    assert_eq!(
        ended(Err(Failed::Elsewhere)),
        (false, Phase::Elsewhere, releases)
    );
    let broken = Err(Failed::Broken("no".into()));
    assert_eq!(ended(broken), (false, Phase::NotInstalled, Vec::new()));
}
