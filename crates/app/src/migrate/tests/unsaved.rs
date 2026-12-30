//! With a file that can't be written for a while.

use std::path::PathBuf;

use super::*;

struct Store(PathBuf);

impl Store {
    fn new(name: &str, values: &Prefs) -> Self {
        let folder = format!("sysbeat-{name}-{}", std::process::id());
        let store = Self(std::env::temp_dir().join(folder));
        std::fs::create_dir_all(&store.0).unwrap();
        let mut prefs = store.open();
        for (name, value) in super::file(values, &modules()) {
            prefs.set(&name, &value).unwrap();
        }
        store
    }

    fn open(&self) -> Prefs {
        Prefs::at(self.0.join("prefs.json"))
    }

    /// Every write locks a file beside this one, which it can't with a folder in its place.
    fn block(&self) {
        std::fs::remove_file(self.lock()).unwrap();
        std::fs::create_dir(self.lock()).unwrap();
    }

    fn unblock(&self) {
        std::fs::remove_dir(self.lock()).unwrap();
    }

    fn lock(&self) -> PathBuf {
        self.0.join("prefs.json.lock")
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// An old file, and one whose conversion was cut short.
fn files() -> [(&'static str, Prefs); 2] {
    let mut cut = prefs(OLD);
    cut_short(&mut cut);
    [("old", prefs(OLD)), ("cut", cut)]
}

fn hide_cpu(profiles: &mut Profiles) {
    profiles.change(None, |settings| {
        settings.set(Module::CPU, |c| c.faces[0].gauge = false);
    });
}

#[test]
fn a_failed_conversion_is_in_use_and_the_next_save_has_all_of_it() {
    let expected = Profiles::load(prefs(OLD), &modules()).normal;
    for (name, file) in files() {
        let store = Store::new(&format!("later-{name}"), &file);
        let prefs = store.open();
        store.block();
        let mut loaded = Profiles::load(prefs, &modules());
        assert_eq!(loaded.normal, expected, "{name}");
        hide_cpu(&mut loaded);
        let who = Some(loaded.add());
        assert!(loaded.save().is_err());
        store.unblock();
        loaded.save().unwrap();
        let again = Profiles::load(store.open(), &modules());
        assert_eq!(again.normal, loaded.normal, "{name}");
        assert!(!again.normal.choice(Module::CPU).faces[0].gauge);
        assert!(again.get(who).is_some());
        let old = legacy_keys(PLUGIN).chain([BACKUP.to_owned()]);
        for key in old {
            assert!(!again.prefs.contains(&key), "{name}: {key}");
        }
    }
}

#[test]
fn a_file_where_nothing_was_saved_since_is_converted_again() {
    let expected = Profiles::load(prefs(OLD), &modules()).normal;
    for (name, file) in files() {
        let store = Store::new(&format!("again-{name}"), &file);
        let prefs = store.open();
        store.block();
        let mut loaded = Profiles::load(prefs, &modules());
        hide_cpu(&mut loaded);
        assert!(loaded.save().is_err());
        store.unblock();
        let again = Profiles::load(store.open(), &modules());
        assert_eq!(again.normal, expected, "{name}");
        assert!(!again.prefs.contains(BACKUP));
    }
}

#[test]
fn plugins_come_and_go_while_nothing_can_be_saved() {
    let expected = Profiles::load(prefs(OLD), &modules()).normal;
    let store = Store::new("plugins", &prefs(OLD));
    let prefs = store.open();
    store.block();
    let mut loaded = Profiles::load(prefs, &Module::BUILT_IN);
    hide_cpu(&mut loaded);
    assert!(loaded.save().is_err());
    for modules in [modules(), Module::BUILT_IN.to_vec(), modules()] {
        loaded.reload(&modules);
        assert!(!loaded.normal.choice(Module::CPU).faces[0].gauge);
        assert_eq!(loaded.normal.style, expected.style);
    }
    assert_eq!(loaded.normal.choice(PLUGIN), expected.choice(PLUGIN));
    store.unblock();
    loaded.save().unwrap();
    let again = Profiles::load(store.open(), &modules());
    assert_eq!(again.normal, loaded.normal);
}
