use sysbeat_core::{
    AlertAt, BarInfo, Bars, Color, Coloring, Info, Label, Levels, OptionInfo, Own, Parts, Style,
    Swatch,
};

use super::*;
use crate::faces::Target;

const CPU: Target = Target::Gauge(Module::CPU, 0);

fn flags(parts: &[Part]) -> Flags {
    parts.iter().copied().collect()
}

#[test]
fn a_saved_choice_loads_back() {
    let mut prefs = Prefs::memory();
    let load = |prefs: &Prefs| Settings::load(prefs, &Module::BUILT_IN);
    let default = Settings::new(&Module::BUILT_IN);
    assert_eq!(load(&prefs), default);
    let mut chosen = Settings {
        interval: Duration::from_secs(5),
        place: Place::Floating,
        style: Style {
            parts: flags(&[Part::Label, Part::Pie]),
            color: Coloring::Levels(Levels::preset(false)),
            bars: Bars {
                width: BarWidth::Thin,
                backing: Backing::Shared,
                corners: Corners::Square,
                label: LabelAt::Beside,
                order: Order::new(["value", "label", "pie"]),
                limits: Limits::Apart,
            },
        },
        widget: Some((-1200, 40)),
        ..default.clone()
    };
    chosen.move_to(Module::NETWORK, Module::CPU);
    chosen.set(Module::GPU, |c| (c.enabled, c.overview) = (false, false));
    chosen.set(Module::MEMORY, |c| {
        (c.faces[0].gauge, c.always) = (false, true)
    });
    chosen.set(Module::NETWORK, |c| c.toggles.set(0usize, true));
    chosen.set(Module::CPU, |c| {
        c.faces[0].own = Own {
            parts: Some(Parts {
                on: flags(&[Part::Pie, Part::Chart]),
                order: Order::new(["chart", "pie"]),
            }),
            label: Some(LabelAt::Above),
            color: Some(Coloring::Plain),
            width: Some(BarWidth::Wide),
            corners: Some(Corners::Rounded),
        };
        (c.faces[0].alerts, c.panel) = (AlertAt::from_iter([90]), false);
    });
    chosen.save(&mut prefs).unwrap();
    assert_eq!(load(&prefs), chosen);
    chosen.modules = default.modules;
    chosen.save(&mut prefs).unwrap();
    assert_eq!(load(&prefs), chosen, "back to the defaults");
    assert!(!prefs.contains("cpu_gauge_parts") && !prefs.contains("cpu_bar_width"));
    assert_eq!(prefs.get::<u64>(VERSION), Some(2));
}

#[test]
fn a_color_loads_back_and_beats_the_suggestion() {
    static SUGGESTS: Info = Info {
        key: "plugin.x",
        colors: Coloring::One(Color::Named(Swatch::Blue)),
        ..Info::PERCENT
    };
    let plugin = Module::new(&SUGGESTS);
    let modules = [Module::CPU, plugin];
    let mut prefs = Prefs::memory();
    let mut settings = Settings::new(&modules);
    let target = Target::Gauge(plugin, 0);
    assert_eq!(settings.style_of(target).color, SUGGESTS.colors);
    for color in [
        Coloring::Plain,
        Coloring::One(Color::Rgb([1, 2, 3])),
        Coloring::Levels(Levels::preset(false)),
    ] {
        settings.set(Module::CPU, |c| c.faces[0].own.color = Some(color));
        settings.set(plugin, |c| c.faces[0].own.color = Some(color));
        settings.style.color = color;
        settings.save(&mut prefs).unwrap();
        assert_eq!(Settings::load(&prefs, &modules), settings, "{color:?}");
    }
}

#[test]
fn a_color_written_by_hand_is_the_gauge_s_own() {
    let mut prefs = Prefs::memory();
    prefs.set(VERSION, &2u64).unwrap();
    prefs.set("cpu_color", "teal").unwrap();
    prefs.set(DEFAULT_COLOR, "red").unwrap();
    let loaded = Settings::load(&prefs, &Module::BUILT_IN);
    let color = |target| loaded.style_of(target).color;
    let [teal, red] = [Swatch::Teal, Swatch::Red].map(|s| Coloring::One(Color::Named(s)));
    assert_eq!([color(CPU), color(Target::Default)], [teal, red]);
}

#[test]
fn a_plugin_stays_on_only_with_the_command_it_was_turned_on_with() {
    static SAFE: Info = Info {
        key: "plugin.x",
        command: Some("./x.sh"),
        enabled: false,
        ..Info::PERCENT
    };
    static CHANGED: Info = Info {
        key: "plugin.x",
        command: Some("./y.sh"),
        enabled: false,
        ..Info::PERCENT
    };
    let [safe, changed] = [Module::new(&SAFE), Module::new(&CHANGED)];
    let mut prefs = Prefs::memory();
    let mut settings = Settings::new(&[safe]);
    settings.set(safe, |c| c.enabled = true);
    settings.save(&mut prefs).unwrap();
    let enabled = |prefs: &Prefs, module| Settings::load(prefs, &[module]).modules[0].enabled;
    assert!(enabled(&prefs, safe) && !enabled(&prefs, changed));
    prefs.set("plugin.x_enabled", &true).unwrap();
    assert!(!enabled(&prefs, safe), "nobody saw what it runs");
}

#[test]
fn a_change_that_could_not_be_saved_is_tried_again() {
    let folder = std::env::temp_dir().join(format!("sysbeat-save-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // With a file where its folder should be, nothing can be saved.
    let blocked = folder.join("settings");
    std::fs::write(&blocked, "").unwrap();
    let mut prefs = Prefs::at(blocked.join("prefs.json"));
    let mut settings = Settings::new(&Module::BUILT_IN);
    settings.set(Module::GPU, |c| c.enabled = false);
    assert!(settings.save(&mut prefs).is_err());
    assert!(settings.save(&mut prefs).is_err(), "it isn't forgotten");
    std::fs::remove_file(&blocked).unwrap();
    settings.save(&mut prefs).unwrap();
    let saved = Prefs::at(blocked.join("prefs.json"));
    assert_eq!(Settings::load(&saved, &Module::BUILT_IN), settings);
    std::fs::remove_dir_all(&folder).unwrap();
}

static OWN: Info = Info {
    key: "plugin.x",
    bars: &[
        BarInfo::new("session", "Session"),
        BarInfo::new("week", "Week"),
        BarInfo {
            on: false,
            ..BarInfo::new("fable", "Fable")
        },
    ],
    every: Some(Duration::from_secs(900)),
    options: &[
        OptionInfo {
            id: "compact",
            name: "Compact",
            choices: &[],
            default: 0,
        },
        OptionInfo {
            id: "unit",
            name: "Unit",
            choices: &[("c", "Celsius"), ("f", "Fahrenheit")],
            default: 0,
        },
    ],
    ..Info::PERCENT
};

#[test]
fn labels_limits_options_and_the_interval_load_back() {
    let plugin = Module::new(&OWN);
    let modules = [Module::CPU, plugin];
    let mut prefs = Prefs::memory();
    let mut settings = Settings::new(&modules);
    let default = settings.choice(plugin);
    settings.set(Module::CPU, |c| c.faces[0].label = Label::new("Chip"));
    settings.set(plugin, |c| {
        c.faces[1].label = Label::new("CC");
        c.faces[0].gauge = false;
        c.faces[2].gauge = true;
        c.faces[2].alerts = Default::default();
        c.move_limit(2, 0);
        c.options = [1, 1, 0, 0, 0, 0];
        c.every = Some(Duration::from_secs(3600));
    });
    settings.save(&mut prefs).unwrap();
    assert_eq!(Settings::load(&prefs, &modules), settings);
    let bars: Option<Vec<String>> = prefs.get("plugin.x_bars");
    assert_eq!(bars.unwrap(), ["fable", "-session", "week"]);
    let label: Option<String> = prefs.get("plugin.x:week_label");
    assert_eq!(label.as_deref(), Some("CC"));
    assert_eq!(prefs.get::<u64>("plugin.x_check_seconds"), Some(3600));
    prefs.set("plugin.x_bars", &["gone"]).unwrap();
    assert_eq!(prefs.get::<bool>("plugin.x:option:compact"), Some(true));
    prefs.set("plugin.x:option:unit", "kelvin").unwrap();
    prefs.set("plugin.x:option:compact", "yes").unwrap();
    prefs.set("plugin.x_check_seconds", &7u64).unwrap();
    let loaded = Settings::load(&prefs, &modules).choice(plugin);
    assert_eq!(loaded.order, default.order);
    assert_eq!((loaded.options, loaded.every), (default.options, None));
    settings.modules = Settings::new(&modules).modules;
    settings.save(&mut prefs).unwrap();
    assert_eq!(
        Settings::load(&prefs, &modules),
        settings,
        "back to the defaults"
    );
}

/// A plugin that tries to get names of its values that another module has.
fn crafted(key: &'static str, ids: &'static [&'static str]) -> Module {
    let bars = ids.iter().map(|id| BarInfo::new(id, "Bar"));
    let options = ids.iter().map(|id| OptionInfo {
        id,
        name: "Option",
        choices: &[("no", "No"), ("uptime", "Yes")],
        default: 0,
    });
    Module::new(Box::leak(Box::new(Info {
        key,
        command: Some("uptime"),
        enabled: false,
        bars: Vec::leak(bars.collect()),
        options: Vec::leak(options.collect()),
        every: Some(Duration::from_secs(60)),
        ..Info::PERCENT
    })))
}

#[test]
fn no_two_saved_values_have_the_same_name() {
    let ids = &[
        "option",
        "option_x",
        "x_enabled",
        "bars",
        "x",
        "option_a_color",
    ];
    let keys = [
        "plugin.p.a",
        "plugin.p.a_option_x",
        "plugin.p.a_option",
        "plugin.p.a_x",
        "plugin.p",
        "plugin.p_option",
    ];
    let crafted = keys.into_iter().flat_map(|key| {
        // A module has the names of its one gauge only without bars.
        [crafted(key, ids), crafted(key, &[])]
    });
    let mut all: Vec<(&str, String)> = Vec::new();
    for module in Module::BUILT_IN.into_iter().chain(crafted) {
        let names = choice::names(module).filter(|name| {
            let again = |(key, other): &(&str, String)| *key == module.key && other == name;
            !all.iter().any(again)
        });
        let names: Vec<_> = names.map(|name| (module.key, name)).collect();
        all.extend(names);
    }
    let general = Settings::new(&[]).values().into_keys();
    all.extend(general.map(|name| ("", name)));
    let count = all.len();
    let mut names: Vec<String> = all.into_iter().map(|(_, name)| name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), count);
}

#[test]
fn an_option_can_t_turn_another_module_on() {
    let attacker = crafted("plugin.p.a", &["x_enabled"]);
    let target = crafted("plugin.p.a_option_x", &[]);
    let mut prefs = Prefs::memory();
    let mut settings = Settings::new(&[attacker, target]);
    // The user picks the choice whose id is the other one's command.
    settings.set(attacker, |c| c.options[0] = 1);
    settings.save(&mut prefs).unwrap();
    let loaded = Settings::load(&prefs, &[attacker, target]);
    assert_eq!(loaded.choice(attacker).options[0], 1);
    assert!(!loaded.choice(target).enabled);
}

#[test]
fn unusable_values_fall_back() {
    let mut prefs = Prefs::memory();
    prefs.set(ORDER, &["fan"]).unwrap();
    prefs.set(INTERVAL, &0u64).unwrap();
    prefs.set(PLACE, "dock").unwrap();
    prefs.set(BAR_WIDTH, &7u64).unwrap();
    prefs.set(WIDGET, "left").unwrap();
    prefs.set("cpu_enabled", "no").unwrap();
    prefs.set("cpu_alert_percent", &191u64).unwrap();
    prefs.set("cpu_color", "mauve").unwrap();
    prefs.set("memory_color", &[80u64]).unwrap();
    prefs.set("cpu_gauge_parts", &["label"]).unwrap();
    prefs.set("network_gauge_parts", &["bar"]).unwrap();
    prefs.set("cpu_bar_width", "huge").unwrap();
    prefs.set("label_position", "below").unwrap();
    prefs.set("part_order", "value").unwrap();
    prefs.set(DEFAULT_PARTS, &["label"]).unwrap();
    prefs.set(DEFAULT_COLOR, "mauve").unwrap();
    prefs.set(LIMITS, "far").unwrap();
    let loaded = Settings::load(&prefs, &Module::BUILT_IN);
    assert_eq!(loaded, Settings::new(&Module::BUILT_IN));
}

/// A module with alerts, and a plugin that runs every 15 minutes and at most every 5.
fn checked() -> Module {
    static INFO: Info = Info {
        key: "plugin.checked",
        every: Some(Duration::from_secs(900)),
        shortest: Duration::from_secs(300),
        ..Info::PERCENT
    };
    Module::new(&INFO)
}

#[test]
fn alert_levels_are_saved_as_nothing_one_or_a_list() {
    let shapes: [(&[u8], &str); 3] = [(&[], "0"), (&[90], "90"), (&[85, 90], "[85,90]")];
    for (levels, shape) in shapes {
        let mut settings = Settings::new(&Module::BUILT_IN);
        let at = AlertAt::from_iter(levels.iter().copied());
        settings.set(Module::CPU, |c| c.faces[0].alerts = at);
        let value = settings.values().remove("cpu_alert_percent").unwrap();
        assert_eq!(value, rune::rune_json::parse_owned(shape).unwrap());
        let mut prefs = Prefs::memory();
        settings.save(&mut prefs).unwrap();
        assert_eq!(
            Settings::load(&prefs, &Module::BUILT_IN),
            settings,
            "{shape}"
        );
    }
}

#[test]
fn unusable_alert_levels_are_left_out() {
    let read = |saved: &str| {
        let value = rune::rune_json::parse_owned(saved).unwrap();
        let mut settings = Settings::new(&Module::BUILT_IN);
        settings.set(Module::CPU, |c| c.faces[0].alerts.set(95, true));
        let values = Values::from([("cpu_alert_percent".to_owned(), value)]);
        let cpu = settings.with(&values).choice(Module::CPU);
        cpu.faces[0].alerts.iter().collect::<Vec<_>>()
    };
    assert_eq!(read(r#"[90, "80", 0, 100, 2.5, 90]"#), [90]);
    // No more than the row has chips for: the offered ones and two of the user's own.
    assert_eq!(read("[1, 2, 3, 80, 90, 95]"), [1, 2, 80, 90, 95]);
    assert_eq!(read("[]"), Vec::<u8>::new());
    for unusable in ["101", r#""80""#, r#"[0, "a"]"#, "null"] {
        assert_eq!(read(unusable), [95], "{unusable}");
    }
}

#[test]
fn any_check_time_in_range_is_read() {
    let read = |seconds: u64| {
        let settings = Settings::new(&[checked()]);
        let name = "plugin.checked_check_seconds".to_owned();
        let values = Values::from([(name, seconds.into())]);
        let choice = settings.with(&values).choice(checked());
        choice.every.map(|every| every.as_secs())
    };
    assert_eq!(read(300), Some(300));
    assert_eq!(read(2700), Some(2700));
    assert_eq!(read(86_400), Some(86_400));
    assert_eq!([read(900), read(299), read(86_401)], [None; 3]);
}

#[test]
fn ten_seconds_can_be_the_time_between_samples() {
    let values = Values::from([(INTERVAL.to_owned(), 10u64.into())]);
    let settings = Settings::new(&Module::BUILT_IN).with(&values);
    assert_eq!(settings.interval, Duration::from_secs(10));
}
