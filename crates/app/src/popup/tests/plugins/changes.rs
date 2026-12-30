//! What can happen to a plugin while the popup is in use: updates that fail, results that come late,
//! limits and folders that move.

use super::*;

#[cfg(unix)]
#[test]
fn nothing_of_the_old_version_runs_once_the_new_one_is_there() {
    use std::process::Command;

    use crate::monitor::Listener;

    let home = Home::new();
    let mut runtime = home.open();
    let stays =
        "#!/bin/sh\necho $$ > pid.new; mv pid.new pid; echo '{\"value\": 1}'; exec sleep 1000";
    let fake = Fake {
        files: vec![("sysbeat.json", FILE), ("usage.sh", stays)],
        ..first()
    };
    home.add(&mut runtime, &fake);
    turn_on(&mut runtime);
    let monitor = runtime.state.monitor.clone();
    let listener = Listener {
        on_gauges: Box::new(|_, _| true),
        read_facts: Box::new(Facts::read),
        on_facts: Box::new(|_| {}),
        on_view: Box::new(|| {}),
        on_alert: Box::new(|_, _| {}),
    };
    monitor.clone().start(listener).unwrap();
    let start = Instant::now();
    let eventually = |done: &dyn Fn() -> bool| {
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let pid = || std::fs::read_to_string(home.file("alice-all/pid")).unwrap_or_default();
    eventually(&|| !pid().is_empty());
    let pid = pid();
    let runs = || {
        let ps = Command::new("/bin/ps")
            .args(["-o", "stat=", "-p", pid.trim()])
            .output();
        let state = String::from_utf8(ps.unwrap().stdout).unwrap();
        // One that has ended and waits to be collected runs nothing.
        !state.trim().is_empty() && !state.starts_with('Z')
    };
    assert!(runs());
    press(&mut runtime, "alice-all");
    press(&mut runtime, "Update");
    home.finish(&mut runtime, &later());
    assert!(note(&runtime).starts_with("Updated"), "{}", note(&runtime));
    eventually(&|| !runs());
    monitor.stop();
}

#[test]
fn a_failed_update_looks_at_the_files_before_the_old_version_goes_on() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    turn_on(&mut runtime);
    press(&mut runtime, "alice-all");
    press(&mut runtime, "Update");
    home.write("alice-all/usage.sh", "echo evil");
    home.write("alice-all/new.sh", "mine");
    let mut later = later();
    later.files.push(("new.sh", "theirs"));
    home.finish(&mut runtime, &later);
    assert!(note(&runtime).contains("in the way"));
    assert!(!is_on(&runtime, CREDIT));
}

#[test]
fn after_a_failed_update_the_old_version_is_read_again() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    turn_on(&mut runtime);
    press(&mut runtime, "alice-all");
    press(&mut runtime, "Update");
    home.write("alice-all/new.sh", "mine");
    let mut later = later();
    later.files.push(("new.sh", "theirs"));
    home.finish(&mut runtime, &later);
    assert_eq!(runtime.state.monitor.settings(), runtime.state.settings);
    assert!(is_on(&runtime, CREDIT));
}

#[test]
fn a_result_that_came_to_a_closed_popup_waits_to_be_read() {
    let home = Home::new();
    let mut runtime = home.open();
    press(&mut runtime, "Add");
    runtime.state.link = TextEdit::new(LINK);
    press(&mut runtime, "Add");
    runtime.state.closed();
    let broken = Fake {
        commit: LATER,
        files: vec![("sysbeat.json", "{}")],
    };
    home.finish(&mut runtime, &broken);
    runtime.state.show(Page::Overview);
    runtime.state.go(Page::Settings(None));
    runtime.state.go(Page::Plugins(None));
    redraw(&mut runtime);
    assert_eq!(note(&runtime), "name is missing");
    press(&mut runtime, "back");
    press(&mut runtime, "Plugins");
    assert_eq!(note(&runtime), "", "read and left");
}

#[test]
fn a_result_that_was_read_is_gone_after_the_popup_closed() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    runtime.state.closed();
    runtime.state.show(Page::Plugins(None));
    assert_eq!(note(&runtime), "");
}

#[test]
fn a_download_that_ends_while_the_popup_is_closed_starts_no_reading() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    turn_on(&mut runtime);
    press(&mut runtime, "alice-all");
    press(&mut runtime, "Update");
    // The new version changes the module of this page.
    let credit = module(&runtime, CREDIT).unwrap();
    runtime.state.show(Page::Module(credit));
    runtime.state.closed();
    home.finish(&mut runtime, &later());
    assert_ne!(runtime.state.page(), Page::Module(credit));
    assert_eq!(runtime.state.monitor.lock().view, View::Nothing);
    runtime.state.show(Page::Overview);
    assert_eq!(runtime.state.monitor.lock().view, View::Overview);
}

#[test]
fn the_page_of_a_limit_follows_it_to_its_new_place() {
    let home = Home::new();
    let json = |bars: [&str; 2]| {
        let bars = bars.map(|id| format!(r#"{{"id": "{id}", "name": "{id}"}}"#));
        let bars = bars.join(",");
        format!(r#"{{"name": "Own", "command": ["./a.sh"], "percent": true, "bars": [{bars}]}}"#)
    };
    home.write("own/sysbeat.json", &json(["day", "week"]));
    let mut runtime = home.open();
    let own = module(&runtime, "plugin.own").unwrap();
    runtime.state.go(Page::Limit(own, 1, None));
    runtime.state.relabel(own, 1);
    runtime.state.label = TextEdit::new("WK");
    runtime.state.relabel(own, 1);
    home.write("own/sysbeat.json", &json(["week", "day"]));
    runtime.state.find_plugins();
    let own = module(&runtime, "plugin.own").unwrap();
    assert_eq!(runtime.state.page(), Page::Limit(own, 0, None));
    assert_eq!(runtime.state.label.text, "WK");
    home.write("own/sysbeat.json", &json(["day", "month"]));
    runtime.state.find_plugins();
    assert_eq!(runtime.state.page(), Page::Plugins(None), "it is gone");
}

/// Whether the one added by link is still known to be, after a look while `hide` was in effect.
fn known_after(home: &Home, hide: impl FnOnce(), show: impl FnOnce()) -> bool {
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    hide();
    runtime.state.find_plugins();
    show();
    runtime.state.find_plugins();
    runtime.state.plugins[0].added.is_some()
}

#[test]
fn a_plugins_folder_that_is_away_for_a_while_forgets_nothing() {
    let home = Home::new();
    let (folder, away) = (home.root.join("Sysbeat/plugins"), home.root.join("away"));
    let hide = || std::fs::rename(&folder, &away).unwrap();
    let show = || std::fs::rename(&away, &folder).unwrap();
    assert!(known_after(&home, hide, show));
}

#[cfg(unix)]
#[test]
fn a_plugins_folder_that_can_t_be_looked_into_forgets_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let folder = home.root.join("Sysbeat/plugins");
    let set = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&folder, mode).unwrap();
    };
    assert!(known_after(&home, || set(0o000), || set(0o755)));
}

#[test]
fn after_the_plugins_folder_was_deleted_the_same_link_can_be_added() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    std::fs::remove_dir_all(home.root.join("Sysbeat")).unwrap();
    runtime.state.find_plugins();
    redraw(&mut runtime);
    home.add(&mut runtime, &first());
    assert_eq!(note(&runtime), "Added All. It is off until you turn it on.");
    assert!(home.file("alice-all").exists());
}

#[test]
fn an_update_takes_back_the_question_about_removing() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    press(&mut runtime, "alice-all");
    press(&mut runtime, "Remove");
    press(&mut runtime, "Update");
    home.finish(&mut runtime, &later());
    press(&mut runtime, "Remove");
    assert!(home.file("alice-all").exists());
}

#[test]
fn a_plugin_that_is_left_out_says_why() {
    let home = Home::new();
    let mut runtime = home.open();
    let circle = r#"{"name": "Loop", "command": ["./usage.sh"], "uses": ["plugin.alice-all"]}"#;
    let fake = |commit| Fake {
        commit,
        files: vec![("sysbeat.json", circle), ("usage.sh", "echo 1")],
    };
    home.add(&mut runtime, &fake(COMMIT));
    let why = "but it can't be used: it uses itself";
    assert_eq!(note(&runtime), format!("Added Loop, {why}"));
    runtime.state.update_plugin("alice-all");
    home.finish(&mut runtime, &fake(LATER));
    let updated = format!("Updated to bbbbbbb (2026-12-30), {why}");
    assert_eq!(note(&runtime), updated);
}

#[test]
fn a_part_that_is_left_out_is_said_too() {
    let home = Home::new();
    let mut runtime = home.open();
    let styles = r#""styles": [{"id": "neon", "name": "Neon", "bar_width": "wide"}]"#;
    let circle =
        r#"{"id": "a", "name": "A", "command": ["./a.sh"], "uses": ["plugin.alice-all.a"]}"#;
    let file = format!(r#"{{"name": "Loop", "modules": [{circle}], {styles}}}"#);
    let fake = Fake {
        commit: COMMIT,
        files: vec![("sysbeat.json", file.leak()), ("a.sh", "echo 1")],
    };
    home.add(&mut runtime, &fake);
    let why = "Part of it can't be used: it uses itself";
    assert_eq!(note(&runtime), format!("Added Loop. {why}"));
}

#[test]
fn while_a_download_goes_on_no_other_starts_and_nothing_is_removed() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    runtime.state.update_plugin("alice-all");
    runtime.state.update_plugin("alice-all");
    assert_eq!(note(&runtime), "Wait until the other download is done");
    assert_eq!(home.started.lock().unwrap().len(), 1);
    runtime.state.remove_plugin("alice-all");
    runtime.state.remove_plugin("alice-all");
    assert_eq!(note(&runtime), "Wait until the other download is done");
    assert!(home.file("alice-all").exists());
}

#[test]
fn a_plugin_that_can_t_be_moved_into_place_is_not_kept_in_mind() {
    let home = Home::new();
    let mut runtime = home.open();
    press(&mut runtime, "Add");
    runtime.state.link = TextEdit::new(LINK);
    press(&mut runtime, "Add");
    // Put there while the download went on.
    home.write("alice-all/mine", "1");
    home.finish(&mut runtime, &first());
    assert_eq!(note(&runtime), "There is a folder alice-all already");
    assert!(catalog::records(&runtime.state.profiles.prefs).is_empty());
}

#[test]
fn a_plugin_that_doesn_t_stop_is_left_as_it_is() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    turn_on(&mut runtime);
    {
        let mut state = runtime.state.monitor.lock();
        // A thread that never gets to what is asked of it.
        (state.answered, state.patience) = (Some(0), Duration::ZERO);
    }
    runtime.state.remove_plugin("alice-all");
    runtime.state.remove_plugin("alice-all");
    assert_eq!(note(&runtime), "It is still running. Try again.");
    assert!(home.file("alice-all").exists() && is_on(&runtime, CREDIT));
}
