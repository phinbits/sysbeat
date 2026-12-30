use rune::rune_json::parse_owned;
use sysbeat_core::{
    Alert, AlertAt, BarInfo, Color, Coloring, Info, LabelAt, Levels, Part, Preset, Style, Swatch,
};

use super::*;
use crate::faces::Target;
use crate::profiles::{CHANGES, Pick, Profiles};

mod unsaved;

static CLAUDE: Info = Info {
    key: "plugin.claude",
    name: "Claude",
    label: "CLD",
    command: Some("sysbeat usage claude"),
    enabled: false,
    bars: &[
        BarInfo {
            label: "CLD",
            ..BarInfo::new("session", "Session")
        },
        BarInfo {
            label: "WK",
            text: false,
            ..BarInfo::new("week", "Week")
        },
        BarInfo {
            label: "FBL",
            on: false,
            ..BarInfo::new("fable", "Fable")
        },
    ],
    alert: Some(Alert {
        limits: &[80, 90, 95],
        below: false,
        title: "Claude is high",
        text: "At {}.",
    }),
    ..Info::PERCENT
};
const PLUGIN: Module = Module::new(&CLAUDE);

fn modules() -> Vec<Module> {
    Module::BUILT_IN.into_iter().chain([PLUGIN]).collect()
}

/// Like the installed version wrote it: bars only, but for the battery and the plugin.
const OLD: &str = r#"{
    "bar_box": "each", "label_position": "above",
    "battery_enabled": false, "battery_gauge_parts": ["label", "value", "bar"],
    "cpu_alert_percent": 90, "cpu_color": [[80, "orange"], [90, "red"]],
    "cpu_gauge_parts": ["bar"], "disk_gauge_parts": ["bar"],
    "disk_color": [[80, "orange"], [90, "red"]], "gpu_gauge_parts": ["bar"],
    "memory_color": "none", "memory_gauge_parts": ["bar"],
    "network_gauge_parts": ["value"],
    "plugin.claude_enabled": "sysbeat usage claude", "plugin.claude_label": "CL",
    "plugin.claude_color": "teal", "plugin.claude_alert_percent": 80,
    "plugin.claude_gauge_parts": ["label", "value", "bar"]
}"#;

fn prefs(json: &str) -> Prefs {
    let mut prefs = Prefs::memory();
    let values = parse_owned(json).unwrap();
    for (name, value) in values.as_object().unwrap().iter() {
        prefs.set(name, value).unwrap();
    }
    prefs
}

/// What there is to convert.
fn left(prefs: &Prefs, modules: &[Module]) -> Option<Values> {
    source(&file(prefs, modules), modules)
}

/// Half of the new values, some of the old ones gone, and the backup.
fn cut_short(prefs: &mut Prefs) {
    let source = left(prefs, &modules()).unwrap();
    let backup = Value::Object(source.into_iter().collect());
    prefs.set(BACKUP, &backup).unwrap();
    prefs.set(VERSION, &CURRENT).unwrap();
    prefs.remove("gpu_gauge_parts").unwrap();
    prefs.remove("plugin.claude_label").unwrap();
}

fn parts(of: &[Part]) -> sysbeat_core::Flags {
    of.iter().copied().collect()
}

fn look(settings: &Settings, module: Module, slot: usize) -> Style {
    settings.style_of(Target::Gauge(module, slot))
}

fn own(settings: &Settings, module: Module, slot: usize) -> sysbeat_core::Own {
    settings.choice(module).faces[slot].own
}

#[test]
fn what_most_built_in_modules_have_becomes_the_default() {
    let loaded = Profiles::load(prefs(OLD), &modules());
    let settings = &loaded.normal;
    assert_eq!(settings.style.parts, parts(&[Part::Bar]));
    // Two levels and two without: the usual one.
    assert_eq!(settings.style.color, Coloring::Plain);
    assert_eq!(settings.style.bars.label, LabelAt::Above);
    for module in [Module::GPU, Module::MEMORY, Module::NETWORK] {
        assert!(!own(settings, module, 0).any(), "{module:?}");
    }
    let cpu = own(settings, Module::CPU, 0);
    assert_eq!(cpu.parts, None);
    assert_eq!(cpu.color, Some(Coloring::Levels(Levels::preset(false))));
    let battery = own(settings, Module::BATTERY, 0);
    assert!(battery.parts.is_some() && battery.color.is_none());
    assert_eq!(
        settings.choice(Module::CPU).faces[0].alerts,
        AlertAt::from_iter([90])
    );
}

#[test]
fn a_plugin_s_chosen_limits_keep_its_label_color_and_alert() {
    let loaded = Profiles::load(prefs(OLD), &modules());
    let settings = &loaded.normal;
    let choice = settings.choice(PLUGIN);
    assert!(choice.enabled);
    assert_eq!(choice.shown().collect::<Vec<_>>(), [0, 1]);
    assert_eq!([choice.label(0), choice.label(1)], ["CL", "WK"]);
    let text = parts(&[Part::Label, Part::Value, Part::Bar]);
    assert_eq!(look(settings, PLUGIN, 0).parts, text);
    assert_eq!(look(settings, PLUGIN, 1).parts, parts(&[Part::Bar]));
    assert_eq!(own(settings, PLUGIN, 1).parts, None);
    let teal = Coloring::One(Color::Named(Swatch::Teal));
    assert_eq!([0, 1].map(|s| look(settings, PLUGIN, s).color), [teal; 2]);
    let alerts = choice.faces.map(|face| face.alerts);
    let eighty = AlertAt::from_iter([80]);
    assert_eq!(alerts[..3], [eighty, eighty, AlertAt::default()]);
    assert!(!own(settings, PLUGIN, 2).any());
    for key in ["plugin.claude_color", "plugin.claude_gauge_parts", BACKUP] {
        assert!(!loaded.prefs.contains(key), "{key}");
    }
}

#[test]
fn converting_again_changes_nothing() {
    let first = Profiles::load(prefs(OLD), &modules());
    let normal = first.normal.clone();
    let again = Profiles::load(first.prefs, &modules());
    assert_eq!(again.normal, normal);
    assert!(left(&again.prefs, &modules()).is_none());
}

#[test]
fn a_conversion_that_was_cut_short_starts_from_what_was_there() {
    let expected = Profiles::load(prefs(OLD), &modules()).normal;
    let mut cut = prefs(OLD);
    cut_short(&mut cut);
    let loaded = Profiles::load(cut, &modules());
    assert_eq!(loaded.normal, expected);
    assert!(!loaded.prefs.contains(BACKUP));
}

#[test]
fn a_new_file_is_left_alone() {
    let loaded = Profiles::load(Prefs::memory(), &modules());
    assert_eq!(loaded.normal, Settings::new(&modules()));
    assert!(!loaded.prefs.contains(VERSION) && !loaded.prefs.contains(BACKUP));
    assert_eq!(Preset::of(&loaded.normal.style), Some(Preset::Standard));
}

#[test]
fn a_plugin_that_comes_back_is_converted_then() {
    let without = Profiles::load(prefs(OLD), &Module::BUILT_IN);
    let mut back = Profiles::load(without.prefs, &modules());
    assert_eq!(back.normal.style.parts, parts(&[Part::Bar]));
    let choice = back.normal.choice(PLUGIN);
    assert_eq!([choice.label(0), choice.label(1)], ["CL", "WK"]);
    assert_eq!(choice.faces[1].alerts, AlertAt::from_iter([80]));
    back.reload(&modules());
    assert_eq!(back.normal.choice(PLUGIN), choice);
}

#[test]
fn a_profile_keeps_saying_the_same() {
    let mut old = prefs(OLD);
    let profiles = parse_owned(
        r#"[{"id": 1, "name": "Desk", "when": "picked", "changes": {
            "label_position": "beside", "cpu_gauge_parts": ["label", "bar"],
            "gpu_color": "red", "plugin.gone_color": "red",
            "plugin.claude_bars": ["week"]}}]"#,
    )
    .unwrap();
    old.set(LIST, &profiles).unwrap();
    let loaded = Profiles::load(old, &modules());
    let normal = &loaded.normal;
    let desk = loaded.settings(Some(1));
    assert_eq!(desk.style.bars.label, LabelAt::Beside);
    assert_eq!(
        look(&desk, Module::CPU, 0).parts,
        parts(&[Part::Label, Part::Bar])
    );
    assert_eq!(look(normal, Module::CPU, 0).parts, parts(&[Part::Bar]));
    let red = Coloring::One(Color::Named(Swatch::Red));
    assert_eq!(look(&desk, Module::GPU, 0).color, red);
    let choice = desk.choice(PLUGIN);
    assert_eq!(choice.shown().collect::<Vec<_>>(), [1]);
    assert_eq!(choice.label(1), "CL");
    let text = parts(&[Part::Label, Part::Value, Part::Bar]);
    assert_eq!(look(&desk, PLUGIN, 1).parts, text);
    assert_eq!(look(normal, PLUGIN, 1).parts, parts(&[Part::Bar]));
    let raw: Vec<Value> = loaded.prefs.get(LIST).unwrap();
    let kept = raw[0].get(CHANGES).unwrap();
    assert!(kept.get("plugin.gone_color").is_some());
}

/// OLD converted, with one more old key in the file, as an older version would write it.
fn with_stray(key: &str, value: &str) -> (Settings, Settings) {
    let first = Profiles::load(prefs(OLD), &modules());
    let normal = first.normal.clone();
    let mut again = first.prefs;
    again.set(key, value).unwrap();
    (normal, Profiles::load(again, &modules()).normal)
}

#[test]
fn an_old_key_leaves_what_the_limits_have_of_their_own() {
    let (before, after) = with_stray("plugin.claude_color", "red");
    let choice = after.choice(PLUGIN);
    assert_eq!(choice.faces, before.choice(PLUGIN).faces);
    // What they leave unset it does fill.
    let mut first = Profiles::load(prefs(OLD), &modules()).prefs;
    for slot in ["session", "week"] {
        first
            .remove(&format!("plugin.claude:{slot}_color"))
            .unwrap();
    }
    first.set("plugin.claude_color", "red").unwrap();
    let filled = Profiles::load(first, &modules()).normal;
    let red = Coloring::One(Color::Named(Swatch::Red));
    assert_eq!([0, 1].map(|s| look(&filled, PLUGIN, s).color), [red; 2]);
    assert_eq!(filled.choice(PLUGIN).label(0), "CL");
    assert_eq!(
        filled.choice(PLUGIN).faces[0].alerts,
        AlertAt::from_iter([80])
    );
}

#[test]
fn an_old_key_changes_nothing_but_what_it_says() {
    let mut file = Profiles::load(prefs(OLD), &modules()).prefs;
    for slot in ["session", "week"] {
        file.remove(&format!("plugin.claude:{slot}_color")).unwrap();
    }
    file.set("default_color", "red").unwrap();
    file.set("plugin.claude_label", "NEW").unwrap();
    let loaded = Profiles::load(file, &modules()).normal;
    assert_eq!([0, 1].map(|s| own(&loaded, PLUGIN, s).color), [None; 2]);
}

const PROFILE: &str = r#"[{"id": 1, "name": "Desk", "when": "picked", "changes": {
    "plugin.claude_label": "DSK", "plugin.claude_color": "red",
    "plugin.claude_alert_percent": 95}}]"#;

#[test]
fn a_profile_s_old_values_are_converted_when_the_plugin_comes_back() {
    let mut old = prefs(r#"{"cpu_gauge_parts": ["bar"]}"#);
    old.set(LIST, &parse_owned(PROFILE).unwrap()).unwrap();
    let without = Profiles::load(old, &Module::BUILT_IN);
    let back = Profiles::load(without.prefs, &modules());
    assert_eq!(
        back.normal.choice(PLUGIN),
        Settings::new(&modules()).choice(PLUGIN)
    );
    let desk = back.settings(Some(1));
    let choice = desk.choice(PLUGIN);
    assert_eq!(choice.label(0), "DSK");
    assert_eq!(choice.faces[0].alerts, AlertAt::from_iter([95]));
    let red = Coloring::One(Color::Named(Swatch::Red));
    assert_eq!(look(&desk, PLUGIN, 0).color, red);
    assert!(left(&back.prefs, &modules()).is_none());
}

#[test]
fn a_plugin_without_saved_parts_follows_the_default() {
    // Most built-in modules show only bars, which is not what the plugin showed then.
    let old = r#"{"cpu_gauge_parts": ["bar"], "gpu_gauge_parts": ["bar"],
        "memory_gauge_parts": ["bar"], "disk_gauge_parts": ["bar"],
        "plugin.claude_color": "red"}"#;
    let loaded = Profiles::load(prefs(old), &modules());
    for slot in 0..3 {
        assert_eq!(own(&loaded.normal, PLUGIN, slot).parts, None, "{slot}");
    }
}

#[test]
fn an_unusable_value_of_a_profile_leaves_the_normal_one() {
    let mut old = prefs(OLD);
    old.set("label_position", "beside").unwrap();
    old.set("bar_box", "shared").unwrap();
    let profiles = r#"[{"id": 1, "name": "Desk", "when": "picked", "changes": {
        "label_position": "sideways", "bar_box": 7, "cpu_alert_percent": 191,
        "cpu_color": "plaid", "cpu_gauge_parts": ["label"],
        "plugin.claude_label": 5, "plugin.claude_alert_percent": 191}}]"#;
    old.set(LIST, &parse_owned(profiles).unwrap()).unwrap();
    let loaded = Profiles::load(old, &modules());
    assert_eq!(loaded.settings(Some(1)), loaded.normal);
}

#[test]
fn a_cut_short_conversion_keeps_a_plugin_that_is_back() {
    let expected = Profiles::load(prefs(OLD), &modules()).normal;
    let mut cut = prefs(OLD);
    let without = left(&cut, &Module::BUILT_IN).unwrap();
    let backup = Value::Object(without.into_iter().collect());
    cut.set(BACKUP, &backup).unwrap();
    let back = Profiles::load(cut, &modules());
    assert_eq!(back.normal.choice(PLUGIN), expected.choice(PLUGIN));
    assert_eq!(back.normal, expected);
}

#[test]
fn a_cut_short_conversion_keeps_the_limits_of_a_plugin_that_is_back() {
    let mut cut = prefs(OLD);
    let old: Vec<String> = legacy_keys(PLUGIN).collect();
    let with_plugin = left(&cut, &modules()).unwrap();
    for name in with_plugin.keys().filter(|n| n.starts_with(PLUGIN.key)) {
        cut.remove(name).unwrap();
    }
    let backup = Value::Object(left(&cut, &Module::BUILT_IN).unwrap().into_iter().collect());
    cut.set(BACKUP, &backup).unwrap();
    cut.set("plugin.claude:week_label", "MINE").unwrap();
    let back = Profiles::load(cut, &modules());
    assert_eq!(back.normal.choice(PLUGIN).label(1), "MINE");
    assert!(old.iter().all(|name| !back.prefs.contains(name)));
}

#[test]
fn a_battery_s_levels_count_for_the_default_as_what_they_say() {
    // Two say the same, one of them of what falls. No other two do.
    let old = r#"{"cpu_color": [[60, "teal"], [70, "red"]], "gpu_color": "none",
        "memory_color": "red", "disk_color": "teal",
        "battery_color": [[40, "teal"], [30, "red"]]}"#;
    let settings = Profiles::load(prefs(old), &modules()).normal;
    let [teal, red] = [Swatch::Teal, Swatch::Red].map(Color::Named);
    let levels = |steps: &[_]| Coloring::Levels(Levels::new(steps).unwrap());
    assert_eq!(settings.style.color, levels(&[(60, teal), (70, red)]));
    for module in [Module::CPU, Module::BATTERY] {
        assert_eq!(own(&settings, module, 0).color, None, "{module:?}");
    }
    let battery = look(&settings, Module::BATTERY, 0).color;
    assert_eq!(battery, levels(&[(40, teal), (30, red)]));
}

#[test]
fn the_picked_profile_stays_picked() {
    let mut old = prefs(OLD);
    let profiles = r#"[{"id": 4, "name": "Desk", "when": "picked", "changes": {}}]"#;
    old.set(LIST, &parse_owned(profiles).unwrap()).unwrap();
    old.set("profile", &4u64).unwrap();
    let first = Profiles::load(old, &modules());
    assert_eq!(first.pick, Pick::Always(Some(4)));
    let again = Profiles::load(first.prefs, &modules());
    assert_eq!(again.pick, Pick::Always(Some(4)));
}

#[test]
fn alerts_of_a_plugin_that_gains_bars_are_kept_in_any_form() {
    for (saved, levels) in [("85", &[85][..]), ("[70, 80, 85]", &[70, 80, 85])] {
        let file = format!(r#"{{"style_version": 2, "plugin.claude_alert_percent": {saved}}}"#);
        let mut old = prefs(&file);
        let profiles = format!(
            r#"[{{"id": 1, "name": "Desk", "when": "picked", "changes": {{
                "plugin.claude_alert_percent": {saved}}}}}]"#
        );
        old.set(LIST, &parse_owned(&profiles).unwrap()).unwrap();
        old.set("plugin.claude_alert_percent", &0u64).unwrap();
        let loaded = Profiles::load(old, &modules());
        let desk = loaded.settings(Some(1)).choice(PLUGIN);
        let expected = AlertAt::from_iter(levels.iter().copied());
        assert_eq!(desk.faces[0].alerts, expected, "profile {saved}");

        let loaded = Profiles::load(prefs(&file), &modules());
        let normal = loaded.normal.choice(PLUGIN);
        assert_eq!(normal.faces[0].alerts, expected, "{saved}");
    }
}
