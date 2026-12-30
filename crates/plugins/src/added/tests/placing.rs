//! What ends up in the user's folder, and what is allowed of it.

use super::*;
use crate::added::place::take_back;
use crate::added::swap::Moves;

const SCRIPT: &str = "echo 1";

fn router() -> Fake {
    Fake::new(&[
        ("sysbeat.json", PLUGIN),
        ("lib/a.sh", "a"),
        ("usage.sh", SCRIPT),
    ])
}

#[test]
fn an_added_plugin_is_there_with_its_version_and_all_its_files() {
    let (place, mut records) = (Place::new(), Records::new());
    assert_eq!(place.add(&router(), &mut records).unwrap(), NAME);
    assert_eq!(
        place.listed(),
        [
            "plugins",
            "plugins/alice-router",
            "plugins/alice-router/lib",
            "plugins/alice-router/lib/a.sh",
            "plugins/alice-router/sysbeat.json",
            "plugins/alice-router/usage.sh",
        ]
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |file: &str| {
            let about = place.plugins().join(NAME).join(file).metadata();
            about.unwrap().permissions().mode() & 0o111
        };
        assert_ne!(mode("usage.sh"), 0);
        assert_eq!(mode("sysbeat.json"), 0);
    }
    let found = place.find(&records);
    let [plugin] = &found.plugins[..] else {
        panic!("{:?}", found.plugins);
    };
    assert_eq!(
        (plugin.id, plugin.name.as_str(), plugin.changed),
        (NAME, "Router", false)
    );
    let [module] = found.modules[..] else {
        panic!("{:?}", found.modules);
    };
    assert!(plugin.has(module) && !module.enabled);
    assert_eq!(
        (module.key, module.command),
        ("plugin.alice-router", Some("./usage.sh"))
    );
    assert!(module.allowed().unwrap().starts_with("./usage.sh\n"));
}

#[test]
fn only_what_was_downloaded_counts_for_what_is_allowed() {
    let (place, mut records) = (Place::new(), Records::new());
    place.add(&router(), &mut records).unwrap();
    let allowed = place.approval(&records);
    let restarted = super::records(&records_json(&records));
    place.write("alice-router/cache.json", "1");
    place.write("alice-router/lib/key", "secret");
    assert_eq!(place.approval(&restarted), allowed);
    let changed = |records: &Records| place.find(records).plugins[0].changed;
    assert!(!changed(&records));
    place.write("alice-router/usage.sh", "echo 2");
    let second = place.approval(&records);
    assert!(second != allowed && changed(&records));
    place.write("alice-router/usage.sh", "echo 3");
    assert_ne!(place.approval(&records), second, "each change asks again");
    place.write("alice-router/usage.sh", SCRIPT);
    assert_eq!(place.approval(&records), allowed);
    std::fs::remove_file(place.plugins().join("alice-router/lib/a.sh")).unwrap();
    assert!(place.approval(&records) != allowed && changed(&records));
}

#[cfg(unix)]
#[test]
fn a_link_in_the_place_of_a_file_is_a_change() {
    let (place, mut records) = (Place::new(), Records::new());
    place.add(&router(), &mut records).unwrap();
    let file = place.plugins().join("alice-router/usage.sh");
    std::fs::rename(&file, place.0.join("same")).unwrap();
    std::os::unix::fs::symlink(place.0.join("same"), &file).unwrap();
    assert!(place.find(&records).plugins[0].changed);
}

#[test]
fn an_update_replaces_the_downloaded_files_and_keeps_all_others() {
    let (place, mut records) = (Place::new(), Records::new());
    let fake = router();
    place.add(&fake, &mut records).unwrap();
    place.write("alice-router/key", "secret");
    let allowed = place.approval(&records);
    let before = place.listed();
    assert_eq!(place.update(&fake, &mut records), Ok(false), "up to date");
    assert_eq!(
        (place.approval(&records), place.listed()),
        (allowed, before)
    );
    fake.release(
        LATER,
        &[
            ("sysbeat.json", PLUGIN),
            ("usage.sh", "echo 2"),
            ("lib", "x"),
        ],
    );
    assert_eq!(place.update(&fake, &mut records), Ok(true));
    let text = |file: &str| place.text(&format!("alice-router/{file}"));
    assert_eq!(text("usage.sh").as_deref(), Some("echo 2"));
    assert_eq!(
        text("lib").as_deref(),
        Some("x"),
        "a file where a folder was"
    );
    assert_eq!(text("key").as_deref(), Some("secret"));
    assert!(!place.0.join("incoming").exists());
    assert_ne!(place.approval(&records), allowed);
    assert!(!place.find(&records).plugins[0].changed);
}

#[test]
fn a_failed_update_leaves_the_old_version() {
    let (place, mut records) = (Place::new(), Records::new());
    let fake = router();
    place.add(&fake, &mut records).unwrap();
    place.write("alice-router/new/mine", "mine");
    let (allowed, before, old) = (place.approval(&records), place.listed(), records.clone());
    for (files, why) in [
        (vec![("sysbeat.json", "{}")], "name is missing"),
        (
            // The user's own file is in the way of the last one.
            vec![
                ("sysbeat.json", PLUGIN),
                ("a/b/c", ""),
                ("new/mine", "theirs"),
            ],
            "Your own new/mine is in the way of a new file",
        ),
        (
            vec![("sysbeat.json", PLUGIN), ("new/mine/x", "")],
            "Your own new/mine/x is in the way of a new file",
        ),
    ] {
        fake.release(LATER, &files);
        assert_eq!(place.update(&fake, &mut records), Err(why.to_owned()));
        assert_eq!((place.listed(), &records), (before.clone(), &old), "{why}");
        assert_eq!(place.approval(&records), allowed, "{why}");
    }
    assert_eq!(place.text("alice-router/new/mine").as_deref(), Some("mine"));
}

#[test]
fn an_update_comes_only_from_the_same_repo() {
    let (place, mut records) = (Place::new(), Records::new());
    let fake = router();
    place.add(&fake, &mut records).unwrap();
    let (before, old) = (place.listed(), records.clone());
    let files = [("sysbeat.json", PLUGIN), ("usage.sh", "echo 2")];
    fake.release(LATER, &files);
    fake.repo_id.set(8);
    let why = place.update(&fake, &mut records).unwrap_err();
    assert!(why.starts_with("Another repo has that name now"), "{why}");
    assert_eq!((place.listed(), &records), (before, &old));
    // As it was saved before the id was kept.
    records.get_mut(NAME).unwrap().repo_id = None;
    let mut records = super::records(&records_json(&records));
    assert_eq!(place.update(&fake, &mut records), Ok(true));
    assert_eq!(records[NAME].repo_id, Some(8));
}

#[test]
fn a_failed_update_puts_a_file_back_where_a_folder_was_new() {
    let (place, mut records) = (Place::new(), Records::new());
    let old = [("a.sh", "a"), ("lib", "old"), ("sysbeat.json", PLUGIN)];
    let fake = Fake::new(&old);
    place.add(&fake, &mut records).unwrap();
    place.write("alice-router/mine", "mine");
    let before = place.listed();
    fake.release(
        LATER,
        &[
            ("lib/x/a.sh", "new"),
            ("mine", ""),
            ("sysbeat.json", PLUGIN),
        ],
    );
    let why = place.update(&fake, &mut records).unwrap_err();
    assert_eq!(why, "Your own mine is in the way of a new file");
    assert_eq!(place.listed(), before);
    for (path, text) in old {
        let now = place.text(&format!("alice-router/{path}"));
        assert_eq!(now.as_deref(), Some(text), "{path}");
    }
    assert!(!place.find(&records).plugins[0].changed);
}

#[test]
fn old_files_that_can_t_go_back_are_kept() {
    let (place, mut records) = (Place::new(), Records::new());
    let old = Fake::new(&[("a.sh", "a"), ("b.sh", "b"), ("sysbeat.json", PLUGIN)]);
    place.add(&old, &mut records).unwrap();
    let (new, aside) = (place.0.join("new"), place.0.join("alice-router-old-1"));
    std::fs::create_dir_all(&aside).unwrap();
    let mut moves = Moves::default();
    let nothing = Added {
        files: Files::default(),
        ..records[NAME].clone()
    };
    let folder = place.plugins().join(NAME);
    moves
        .swap((&new, &nothing), (&folder, &records[NAME]), &aside)
        .unwrap();
    place.write("alice-router/b.sh/in-the-way", "");
    let why = take_back(moves, "It failed".into(), &aside);
    assert!(
        why.starts_with("It failed. Some old files") && why.contains("folder alice-router-old-1"),
        "{why}"
    );
    tidy(&place.plugins());
    assert_eq!(std::fs::read_to_string(aside.join("b.sh")).unwrap(), "b");
    assert_eq!(place.text("alice-router/a.sh").as_deref(), Some("a"));
    assert_eq!(
        place.text("alice-router/sysbeat.json").as_deref(),
        Some(PLUGIN)
    );
}

#[test]
fn new_files_that_can_t_go_back_are_said() {
    let (place, mut records) = (Place::new(), Records::new());
    let one = Fake::new(&[("sysbeat.json", PLUGIN)]);
    place.add(&one, &mut records).unwrap();
    let (new, aside) = (place.0.join("new"), place.0.join("alice-router-old-1"));
    std::fs::create_dir_all(&new).unwrap();
    std::fs::create_dir_all(&aside).unwrap();
    std::fs::write(new.join("b.sh"), "b").unwrap();
    let with = |files: Files| Added {
        files,
        ..records[NAME].clone()
    };
    let mut added = Files::default();
    added.0.insert("b.sh".into(), files::hash(b"b"));
    let (added, nothing) = (with(added), with(Files::default()));
    let mut moves = Moves::default();
    moves
        .swap(
            (&new, &added),
            (&place.plugins().join(NAME), &nothing),
            &aside,
        )
        .unwrap();
    std::fs::create_dir_all(new.join("b.sh/in-the-way")).unwrap();
    let why = take_back(moves, "It failed".into(), &aside);
    assert!(why.starts_with("It failed. Some new files"), "{why}");
    assert!(!aside.exists(), "nothing is in it");
}

#[test]
fn what_an_earlier_update_left_aside_stays() {
    let (place, mut records) = (Place::new(), Records::new());
    let fake = router();
    place.add(&fake, &mut records).unwrap();
    let left = place.0.join("alice-router-old-1");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("usage.sh"), "echo 0").unwrap();
    fake.release(LATER, &[("sysbeat.json", PLUGIN), ("usage.sh", "echo 2")]);
    assert_eq!(place.update(&fake, &mut records), Ok(true));
    let kept = std::fs::read_to_string(left.join("usage.sh")).unwrap();
    assert_eq!(kept, "echo 0");
    assert!(!place.0.join("alice-router-old-2").exists());
}

#[test]
fn files_that_grew_past_the_limit_of_all_are_not_read() {
    let place = Place::new();
    let large = "x".repeat(4 * 1024 * 1024);
    let mut files = Files::default();
    for path in ["a", "b", "c", "d"] {
        let text = if path == "d" { "d" } else { &large };
        place.write(path, text);
        files.0.insert(path.into(), files::hash(text.as_bytes()));
    }
    let states = files.states(&place.plugins());
    let read = |state: &State| matches!(state, State::Hash(_));
    let read: Vec<bool> = states.iter().map(|(_, state)| read(state)).collect();
    assert_eq!(read, [true, true, false, true]);
    assert!(!files.are(&states));
}

#[cfg(unix)]
#[test]
fn an_update_never_leaves_the_folder_through_a_link() {
    let (place, mut records) = (Place::new(), Records::new());
    let fake = router();
    place.add(&fake, &mut records).unwrap();
    let elsewhere = place.0.join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("a.sh"), "a").unwrap();
    std::fs::remove_dir_all(place.plugins().join("alice-router/lib")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, place.plugins().join("alice-router/lib")).unwrap();
    assert!(place.find(&records).plugins[0].changed);
    fake.release(LATER, &[("sysbeat.json", PLUGIN), ("lib/b.sh", "b")]);
    assert!(place.update(&fake, &mut records).is_err());
    let left: Vec<_> = std::fs::read_dir(&elsewhere).unwrap().flatten().collect();
    assert_eq!(left.len(), 1, "{left:?}");
    // Only the link goes, and not what it leads to.
    remove(&place.plugins(), NAME).unwrap();
    assert!(elsewhere.join("a.sh").exists());
}

#[test]
fn the_same_version_added_again_is_another_one_to_allow() {
    let (place, mut records) = (Place::new(), Records::new());
    place.add(&router(), &mut records).unwrap();
    let allowed = place.approval(&records);
    remove(&place.plugins(), NAME).unwrap();
    records.clear();
    assert_eq!(place.listed(), ["plugins"]);
    place.add(&router(), &mut records).unwrap();
    assert_ne!(place.approval(&records), allowed);
}

#[test]
fn a_folder_put_there_by_hand_can_t_claim_to_be_from_a_link() {
    let (place, mut records) = (Place::new(), Records::new());
    place.add(&router(), &mut records).unwrap();
    place.write("copy/sysbeat.json", PLUGIN);
    place.write("copy/usage.sh", SCRIPT);
    let found = place.find(&records);
    let copy = found.plugins.iter().find(|p| p.id == "copy").unwrap();
    assert!(copy.added.is_none());
    let module = found.modules.iter().find(|m| copy.has(**m)).unwrap();
    assert_eq!(module.allowed(), Some("./usage.sh"), "the command as ever");
}

#[test]
fn a_folder_s_name_is_nobody_else_s() {
    let place = Place::new();
    let mut records = Records::new();
    let name = |link: &str, records: &Records| {
        folder_name(&place.plugins(), &Link::parse(link).unwrap(), records).unwrap()
    };
    assert_eq!(
        name("github.com/alice/open.router", &records),
        "alice-open-router"
    );
    let folder = "github.com/alice/all/tree/main/my%20plugins/a";
    assert_eq!(name(folder, &records), "alice-all-my-plugins-a");
    assert_eq!(
        name("github.com/OpenCode/go", &records),
        "OpenCode-go-2",
        "a bundled one's"
    );
    let long = format!("github.com/alice/{}", "x".repeat(60));
    assert_eq!(name(&long, &records).len(), 32);
    // Two repos that would be called the same.
    place.write("a-b-c/sysbeat.json", PLUGIN);
    assert_eq!(name("github.com/A/b-c", &records), "A-b-c-2");
    let added = Added {
        link: Link::parse("github.com/a-b/c").unwrap(),
        version: Version {
            commit: COMMIT.into(),
            tag: None,
            date: String::new(),
        },
        repo_id: None,
        nonce: String::new(),
        files: Files::default(),
    };
    records.insert("a-b-c-2".to_owned(), added);
    assert_eq!(name("github.com/A/b-c", &records), "A-b-c-3");
    place.write(&format!("alice-{}/x", "x".repeat(26)), "");
    let second = name(&long, &records);
    assert!(second.len() == 32 && second.ends_with("xx-2"), "{second}");
}

#[test]
fn one_that_can_t_be_read_stays_in_the_list() {
    let (place, mut records) = (Place::new(), Records::new());
    place.add(&router(), &mut records).unwrap();
    std::fs::remove_file(place.plugins().join("alice-router/sysbeat.json")).unwrap();
    let found = place.find(&records);
    assert!(found.modules.is_empty() && found.problems.len() == 1);
    assert_eq!(found.plugins[0].name, NAME);
    assert!(found.plugins[0].changed);
}

#[test]
fn a_changed_file_asks_again_for_every_module_of_the_plugin() {
    let (place, mut records) = (Place::new(), Records::new());
    let json = r#"{"name": "All", "modules": [
        {"id": "a", "name": "A", "command": ["./usage.sh", "a"]},
        {"id": "b", "name": "B", "command": ["./usage.sh", "b"]}]}"#;
    let fake = Fake::new(&[("sysbeat.json", json), ("usage.sh", SCRIPT)]);
    place.add(&fake, &mut records).unwrap();
    let allowed = || {
        let modules = place.find(&records).modules.into_iter();
        modules.map(|m| m.allowed().unwrap()).collect::<Vec<_>>()
    };
    let before = allowed();
    assert_ne!(before[0], before[1]);
    place.write("alice-router/usage.sh", "x");
    let after = allowed();
    assert!(before[0] != after[0] && before[1] != after[1]);
}

#[test]
fn what_a_cut_off_download_left_is_tidied() {
    let place = Place::new();
    let half = place.0.join("incoming/1/new/alice-router");
    std::fs::create_dir_all(&half).unwrap();
    std::fs::write(half.join("sysbeat.json"), PLUGIN).unwrap();
    assert!(place.find(&Records::new()).plugins.is_empty());
    tidy(&place.plugins());
    assert_eq!(place.listed(), ["plugins"]);
}

#[test]
fn a_bad_icon_is_refused_before_anything_is_replaced() {
    let (place, mut records) = (Place::new(), Records::new());
    let fake = router();
    place.add(&fake, &mut records).unwrap();
    let (allowed, before) = (place.approval(&records), place.listed());
    let json = r#"{"name": "Router", "command": ["./usage.sh"], "icon": "a.svg"}"#;
    let red = r#"<svg viewBox="0 0 16 16"><path d="M1 1h2" fill="red"/></svg>"#;
    fake.release(LATER, &[("sysbeat.json", json), ("a.svg", red)]);
    let why = place.update(&fake, &mut records).unwrap_err();
    assert_eq!(why, "a.svg has colours of its own, use currentColor");
    assert_eq!(
        (place.approval(&records), place.listed()),
        (allowed, before)
    );
}
