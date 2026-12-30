//! Plugins from GitHub, from the link to the page that asks, with real folders and a made-up GitHub.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use sysbeat_plugins::{Fetch, Request, download};

use super::*;
use crate::catalog;
use crate::downloads::Job;
use crate::profiles::When;

const COMMIT: &str = "3f2a91c0000000000000000000000000000000aa";
const LATER: &str = "bbbbbbb0000000000000000000000000000000bb";
const LINK: &str = "https://github.com/alice/all";
const CREDIT: &str = "plugin.alice-all.credit";
const KEYS: &str = "plugin.alice-all.keys";
const FILE: &str = r#"{"name": "All", "modules": [
    {"id": "credit", "name": "Credit", "command": ["./usage.sh", "credit"]},
    {"id": "keys", "name": "Keys", "command": ["./usage.sh", "keys"]}],
    "styles": [{"id": "neon", "name": "Neon", "bar_width": "wide", "colors": "teal"},
        {"id": "pies", "name": "Pies", "limits": "apart"}]}"#;

/// GitHub with one repo without releases.
struct Fake {
    commit: &'static str,
    files: Vec<(&'static str, &'static str)>,
}

impl Fetch for Fake {
    fn ask(&self, url: &str) -> Result<(u16, String), String> {
        if url.ends_with("/releases/latest") {
            return Ok((404, "{}".into()));
        }
        if url.ends_with("/repos/alice/all") {
            return Ok((200, r#"{"id": 1}"#.into()));
        }
        let hash = "c".repeat(40);
        if url.contains("/commits/") {
            let commit = self.commit;
            return Ok((
                200,
                format!(
                    r#"{{"sha": "{commit}", "commit": {{"tree": {{"sha": "{hash}"}},
                        "committer": {{"date": "2026-12-30T10:00:00Z"}}}}}}"#
                ),
            ));
        }
        let files = self.files.iter().map(|(path, text)| {
            let size = text.len();
            format!(r#"{{"path": "{path}", "mode": "100755", "type": "blob", "size": {size}}}"#)
        });
        let files = files.collect::<Vec<_>>().join(",");
        Ok((200, format!(r#"{{"tree": [{files}], "truncated": false}}"#)))
    }

    fn download(&self, urls: &[String], folder: &Path) -> Result<(), String> {
        assert_eq!(urls.len(), self.files.len());
        for (number, (_, text)) in self.files.iter().enumerate() {
            std::fs::write(folder.join(number.to_string()), text).unwrap();
        }
        Ok(())
    }
}

fn first() -> Fake {
    Fake {
        commit: COMMIT,
        files: vec![("sysbeat.json", FILE), ("usage.sh", "echo 1")],
    }
}

fn later() -> Fake {
    Fake {
        commit: LATER,
        files: vec![("sysbeat.json", FILE), ("usage.sh", "echo 2")],
    }
}

type Started = Arc<Mutex<Vec<(Job, Request, PathBuf)>>>;

/// The app with its settings and plugins in a folder of its own.
struct Home {
    root: PathBuf,
    started: Started,
}

impl Home {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("sysbeat-home-{}-{count}", std::process::id());
        let root = std::env::temp_dir().join(name);
        std::fs::create_dir_all(root.join("Sysbeat/plugins")).unwrap();
        Self {
            root,
            started: Started::default(),
        }
    }

    fn file(&self, path: &str) -> PathBuf {
        self.root.join("Sysbeat/plugins").join(path)
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.file(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    /// Starts it with what the settings file has, on the Plugins page.
    fn open(&self) -> Runtime<Popup> {
        let load = || {
            let prefs = Prefs::at(self.root.join("dev.sysbeat.app/prefs.json"));
            let found = catalog::find(&prefs);
            (Profiles::load(prefs, &found.modules), found.plugins)
        };
        let monitor = Monitor::new(load().0.normal);
        let handle = popup_app(monitor.clone(), load()).handle();
        let mut popup = Popup::new(monitor, load(), handle);
        let started = self.started.clone();
        popup.downloader = Box::new(move |job, request, folder| {
            started.lock().unwrap().push((job, request, folder));
        });
        popup.show(Page::Settings(None));
        popup.go(Page::Plugins(None));
        shown(popup)
    }

    /// Ends the download that was started.
    fn finish(&self, runtime: &mut Runtime<Popup>, fake: &Fake) {
        let (job, request, folder) = self.started.lock().unwrap().remove(0);
        let answer = download(fake, &folder, &request);
        runtime.state.downloaded(job, answer);
        redraw(runtime);
    }

    fn add(&self, runtime: &mut Runtime<Popup>, fake: &Fake) {
        press(runtime, "Add");
        runtime.state.link = TextEdit::new(LINK);
        press(runtime, "Add");
        assert!(runtime.find("Add").is_none(), "one at a time");
        self.finish(runtime, fake);
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn module(runtime: &Runtime<Popup>, key: &str) -> Option<Module> {
    let mut modules = runtime.state.settings.modules.iter().map(|c| c.module);
    modules.find(|m| m.key == key)
}

fn is_on(runtime: &Runtime<Popup>, key: &str) -> bool {
    let module = module(runtime, key).unwrap();
    runtime.state.monitor.settings().choice(module).enabled
}

fn note(runtime: &Runtime<Popup>) -> &str {
    let note = runtime.state.note.as_ref();
    note.map_or("", |(_, note)| note)
}

/// After a change that came from no press.
fn redraw(runtime: &mut Runtime<Popup>) {
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
}

/// From the Plugins page.
fn turn_on(runtime: &mut Runtime<Popup>) {
    press(runtime, "alice-all");
    press(runtime, &format!("enable-{CREDIT}"));
    press(runtime, "Turn on");
    press(runtime, "back");
    assert!(is_on(runtime, CREDIT));
}

fn asks(runtime: &Runtime<Popup>) -> bool {
    matches!(runtime.state.page, Page::Consent(..))
}

#[test]
fn a_plugin_added_by_link_is_listed_and_every_module_asks_once() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    assert_eq!(note(&runtime), "Added All. It is off until you turn it on.");
    assert!(!is_on(&runtime, CREDIT) && !is_on(&runtime, KEYS));
    assert!(runtime.find(CREDIT).is_none(), "one row for all of it");
    press(&mut runtime, "alice-all");
    press(&mut runtime, &format!("enable-{CREDIT}"));
    assert!(asks(&runtime));
    press(&mut runtime, "Turn on");
    assert_eq!(runtime.state.page, Page::Plugin("alice-all", None));
    assert!(is_on(&runtime, CREDIT) && !is_on(&runtime, KEYS));
    press(&mut runtime, &format!("enable-{CREDIT}"));
    press(&mut runtime, &format!("enable-{CREDIT}"));
    assert!(
        is_on(&runtime, CREDIT),
        "the same version isn't asked twice"
    );
    press(&mut runtime, &format!("enable-{KEYS}"));
    assert!(asks(&runtime));
    home.write("alice-all/cache.json", "1");
    let runtime = home.open();
    assert!(is_on(&runtime, CREDIT), "also after a restart");
}

#[test]
fn a_changed_file_turns_all_off_and_the_page_says_so() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    turn_on(&mut runtime);
    home.write("alice-all/usage.sh", "echo evil");
    let mut runtime = home.open();
    assert!(!is_on(&runtime, CREDIT));
    press(&mut runtime, "alice-all");
    press(&mut runtime, &format!("enable-{CREDIT}"));
    assert!(asks(&runtime) && runtime.state.plugins[0].changed);
    // Once more while the page is open: what is turned on is what was shown.
    home.write("alice-all/usage.sh", "echo worse");
    press(&mut runtime, "Turn on");
    assert!(asks(&runtime) && !is_on(&runtime, CREDIT));
    press(&mut runtime, "Turn on");
    assert!(is_on(&runtime, CREDIT));
    std::fs::remove_file(home.file("alice-all/usage.sh")).unwrap();
    runtime.state.find_plugins();
    assert!(!is_on(&runtime, CREDIT), "missing is changed too");
}

#[test]
fn an_update_asks_again_and_the_same_version_changes_nothing() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    turn_on(&mut runtime);
    press(&mut runtime, "alice-all");
    press(&mut runtime, "Update");
    assert!(runtime.find("Update").is_none() && runtime.find("Remove").is_none());
    home.finish(&mut runtime, &first());
    assert_eq!(note(&runtime), "Up to date");
    assert!(is_on(&runtime, CREDIT));
    home.write("alice-all/key", "mine");
    press(&mut runtime, "Update");
    assert_eq!(note(&runtime), "");
    // The popup closes, and the update goes on.
    runtime.state.closed();
    home.finish(&mut runtime, &later());
    let updated = "Updated to bbbbbbb (2026-12-30). It is off until you turn it on again.";
    assert_eq!(note(&runtime), updated);
    assert_eq!(runtime.state.page, Page::Plugin("alice-all", None));
    assert!(!is_on(&runtime, CREDIT));
    assert_eq!(
        std::fs::read_to_string(home.file("alice-all/key")).unwrap(),
        "mine"
    );
    press(&mut runtime, &format!("enable-{CREDIT}"));
    assert!(asks(&runtime));
    press(&mut runtime, "Turn on");
    assert!(is_on(&home.open(), CREDIT));
}

#[test]
fn the_same_version_with_a_changed_file_is_left_alone_and_said() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    home.write("alice-all/usage.sh", "mine");
    press(&mut runtime, "alice-all");
    press(&mut runtime, "Update");
    home.finish(&mut runtime, &first());
    assert!(note(&runtime).starts_with("Up to date, but its files changed."));
    let script = std::fs::read_to_string(home.file("alice-all/usage.sh"));
    assert_eq!(script.unwrap(), "mine");
}

#[test]
fn a_failed_download_changes_nothing_and_says_why() {
    let home = Home::new();
    let mut runtime = home.open();
    let broken = Fake {
        commit: LATER,
        files: vec![("sysbeat.json", "{}")],
    };
    home.add(&mut runtime, &broken);
    assert_eq!(note(&runtime), "name is missing");
    assert_eq!(runtime.state.link.text, LINK, "to be corrected");
    assert!(runtime.state.plugins.is_empty());
    assert!(catalog::records(&runtime.state.profiles.prefs).is_empty());
    press(&mut runtime, "Cancel");
    home.add(&mut runtime, &first());
    turn_on(&mut runtime);
    press(&mut runtime, "alice-all");
    press(&mut runtime, "Update");
    home.finish(&mut runtime, &broken);
    assert_eq!(note(&runtime), "name is missing");
    assert!(is_on(&runtime, CREDIT) && is_on(&home.open(), CREDIT));
    // One that only fails when it is moved into place.
    home.write("alice-all/new.sh", "mine");
    press(&mut runtime, "Update");
    let mut later = later();
    later.files.push(("new.sh", "theirs"));
    home.finish(&mut runtime, &later);
    assert!(note(&runtime).contains("in the way"));
    assert!(is_on(&runtime, CREDIT) && is_on(&home.open(), CREDIT));
}

#[test]
fn a_bad_link_or_one_that_is_there_starts_nothing() {
    let home = Home::new();
    let mut runtime = home.open();
    press(&mut runtime, "Add");
    for bad in ["", "https://example.com/a/b"] {
        runtime.state.link = TextEdit::new(bad);
        press(&mut runtime, "Add");
        assert!(note(&runtime).starts_with("That isn't a link"), "{bad}");
    }
    press(&mut runtime, "Cancel");
    home.add(&mut runtime, &first());
    press(&mut runtime, "Add");
    runtime.state.link = TextEdit::new("github.com/Alice/ALL/tree/main");
    press(&mut runtime, "Add");
    assert_eq!(note(&runtime), "That plugin is here already: All");
    assert!(home.started.lock().unwrap().is_empty());
}

#[test]
fn enter_takes_the_link_and_escape_or_leaving_the_field_asks_nobody() {
    let home = Home::new();
    let mut runtime = home.open();
    let key = |runtime: &mut Runtime<Popup>, key| {
        runtime.key(KeyEvent {
            key,
            mods: Default::default(),
        });
        redraw(runtime);
    };
    press(&mut runtime, "Add");
    for letter in LINK.chars() {
        key(&mut runtime, Key::Text(letter.to_string()));
    }
    assert_eq!(runtime.state.link.text, LINK, "it is typed into at once");
    runtime.state.back();
    runtime.state.go(Page::Plugins(None));
    redraw(&mut runtime);
    assert!(home.started.lock().unwrap().is_empty());
    press(&mut runtime, "link");
    key(&mut runtime, Key::Escape);
    assert!(!runtime.state.linking && runtime.find("Add").is_some());
    press(&mut runtime, "Add");
    runtime.state.link.text = LINK.to_owned();
    key(&mut runtime, Key::Enter);
    assert_eq!(home.started.lock().unwrap().len(), 1);
}

#[test]
fn removing_takes_two_presses_and_forgets_all_of_it() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    turn_on(&mut runtime);
    press(&mut runtime, "alice-all");
    press(&mut runtime, "Remove");
    assert!(home.file("alice-all").exists());
    press(&mut runtime, "Remove? Press again");
    assert!(!home.file("alice-all").exists());
    assert_eq!(runtime.state.page, Page::Plugins(None));
    assert!(module(&runtime, CREDIT).is_none());
    let prefs = std::fs::read_to_string(home.root.join("dev.sysbeat.app/prefs.json")).unwrap();
    assert!(
        !prefs.contains("usage.sh") && !prefs.contains("alice/all"),
        "{prefs}"
    );
    home.add(&mut runtime, &first());
    assert!(!is_on(&runtime, CREDIT));
    press(&mut runtime, "alice-all");
    press(&mut runtime, &format!("enable-{CREDIT}"));
    assert!(asks(&runtime), "the same version asks again");
}

#[test]
fn a_profile_asks_too_and_an_update_turns_it_off_there() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    let popup = &mut runtime.state;
    let who = Some(popup.profiles.add());
    popup.set_when(who, When::Picked);
    popup.go(Page::Settings(who));
    popup.go(Page::Plugins(who));
    redraw(&mut runtime);
    let on = |runtime: &Runtime<Popup>, who| {
        let module = module(runtime, CREDIT).unwrap();
        runtime.state.profiles.settings(who).choice(module).enabled
    };
    press(&mut runtime, "alice-all");
    press(&mut runtime, &format!("enable-{CREDIT}"));
    assert!(asks(&runtime));
    press(&mut runtime, "Turn on");
    assert!(on(&runtime, who) && !on(&runtime, None));
    press(&mut runtime, "Update");
    home.finish(&mut runtime, &later());
    assert!(!on(&runtime, who) && !on(&runtime, None));
    assert_eq!(runtime.state.profiles.get(who).unwrap().len(), 0);
    press(&mut runtime, &format!("enable-{CREDIT}"));
    press(&mut runtime, "Turn on");
    // Allowed once, it is so for the normal settings too.
    runtime.state.show(Page::Plugin("alice-all", None));
    redraw(&mut runtime);
    press(&mut runtime, &format!("enable-{CREDIT}"));
    assert!(on(&runtime, None) && !asks(&runtime));
}

#[test]
fn one_put_there_by_hand_goes_by_its_command_alone() {
    let home = Home::new();
    let json = |command: &str| format!(r#"{{"name": "Own", "command": ["{command}"]}}"#);
    home.write("own/sysbeat.json", &json("./a.sh"));
    let mut runtime = home.open();
    press(&mut runtime, "enable-plugin.own");
    assert!(asks(&runtime));
    assert!(runtime.find("View code").is_none() && runtime.find("version").is_none());
    press(&mut runtime, "Turn on");
    let saved = runtime
        .state
        .profiles
        .prefs
        .get::<String>("plugin.own_enabled");
    assert_eq!(saved.as_deref(), Some("./a.sh"), "as ever");
    home.write("own/a.sh", "echo changed");
    let mut runtime = home.open();
    assert!(is_on(&runtime, "plugin.own"));
    home.write("own/sysbeat.json", &json("./b.sh"));
    runtime.state.find_plugins();
    redraw(&mut runtime);
    assert!(!is_on(&runtime, "plugin.own"));
    press(&mut runtime, "enable-plugin.own");
    assert!(asks(&runtime));
}

#[test]
fn a_folder_put_where_one_from_a_link_was_isn_t_from_there() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    std::fs::remove_dir_all(home.file("alice-all")).unwrap();
    runtime.state.find_plugins();
    home.write("alice-all/sysbeat.json", FILE);
    runtime.state.find_plugins();
    assert_eq!(runtime.state.plugins[0].added, None);
}

#[test]
fn view_code_opens_the_saved_version() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    press(&mut runtime, "alice-all");
    let plugin = &runtime.state.plugins[0];
    let code = plugin.added.as_ref().unwrap().code();
    assert_eq!(code, format!("https://github.com/alice/all/tree/{COMMIT}"));
    press(&mut runtime, "View code");
    assert_eq!(runtime.state.save_error, None);
}

#[test]
fn a_shared_style_is_copied_and_stays_when_its_plugin_goes() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    runtime.state.show(Page::DefaultStyle(None));
    redraw(&mut runtime);
    assert!(
        runtime.find("Pies 2").is_some(),
        "told apart from the app's own"
    );
    assert_eq!(default_style_page::summary(&runtime.state), "Standard");
    let before = runtime.state.settings.style;
    press(&mut runtime, "Neon");
    let style = runtime.state.settings.style;
    assert_eq!(style.bars.width, BarWidth::Wide);
    assert_eq!(
        (style.parts, style.bars.label),
        (before.parts, before.bars.label)
    );
    // The app's own look fits as well, as the style sets nothing of that.
    assert_eq!(default_style_page::summary(&runtime.state), "Neon");
    press(&mut runtime, "part-chart");
    assert_eq!(default_style_page::summary(&runtime.state), "Neon");
    let style = runtime.state.settings.style;
    runtime.state.show(Page::Plugin("alice-all", None));
    redraw(&mut runtime);
    press(&mut runtime, "Remove");
    press(&mut runtime, "Remove? Press again");
    assert_eq!(runtime.state.settings.style, style);
    assert_eq!(default_style_page::summary(&runtime.state), "Custom");
    assert_eq!(home.open().state.settings.style, style);
}

#[test]
fn a_shared_style_picked_for_a_profile_stays_in_it() {
    let home = Home::new();
    let mut runtime = home.open();
    home.add(&mut runtime, &first());
    let who = Some(runtime.state.profiles.add());
    runtime.state.show(Page::DefaultStyle(who));
    redraw(&mut runtime);
    press(&mut runtime, "Neon");
    let width = |who| runtime.state.profiles.settings(who).style.bars.width;
    assert_eq!(width(who), BarWidth::Wide);
    assert_ne!(width(None), BarWidth::Wide);
}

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
