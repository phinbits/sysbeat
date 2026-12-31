//! Fixed states for snapshots: `--snap popup.png --scene busy`.

use std::time::Duration;

use rune::TextEdit;
use sysbeat_core::{
    Alert, BarInfo, Color, Coloring, Info, LabelAt, Levels, Line, Module, OptionInfo, Order, Part,
    Preset, Reading, Swatch,
};

use crate::downloads::Job;
use crate::faces::Target;
use crate::monitor::Data;
use crate::popup::{Page, Popup};
use crate::profiles::When;
use crate::profiles_page::Ending;
use crate::settings::Settings;
use crate::typed::Field;
use crate::updates::Phase;

mod icons;
mod shared;
mod updates;

use shared::{LINKED, LONG, LONGEST, OWN_LOOKS, ROUTER, add_shared};

type Scene = (&'static str, fn(&mut Popup));

pub const ALL: [Scene; 80] = [
    ("busy", |popup| page(popup, Page::Overview)),
    ("no-battery", |popup| {
        change(popup, |settings| {
            settings.modules.retain(|c| c.module != Module::BATTERY);
        });
        page(popup, Page::Overview);
        popup.fill(Module::GPU, Data::new(LENGTH));
    }),
    ("empty", |popup| {
        change(popup, |settings| settings.modules.clear());
        popup.show(Page::Overview);
    }),
    ("settings", |popup| {
        add_plugin(popup);
        popup.show(Page::Settings(None));
    }),
    ("settings-unsaved", |popup| {
        popup.show(Page::Settings(None));
        popup.save_error =
            Some("Not saved: can't save preferences: No space left on device".into());
    }),
    ("no-room", |popup| {
        popup.no_room = true;
        page(popup, Page::Overview);
    }),
    ("settings-no-room", |popup| {
        popup.no_room = true;
        add_profiles(popup);
        popup.show(Page::Settings(Some(1)));
    }),
    ("profiles", |popup| {
        add_profiles(popup);
        popup.show(Page::Profiles);
    }),
    ("profile", |popup| {
        add_profiles(popup);
        popup.show(Page::Profile(1));
    }),
    ("profile-in-use", |popup| {
        add_profiles(popup);
        page(popup, Page::Overview);
    }),
    ("cpu", |popup| page(popup, Page::Module(Module::CPU))),
    ("gpu", |popup| page(popup, Page::Module(Module::GPU))),
    ("memory", |popup| page(popup, Page::Module(Module::MEMORY))),
    ("network", |popup| {
        page(popup, Page::Module(Module::NETWORK));
    }),
    ("disk", |popup| page(popup, Page::Module(Module::DISK))),
    ("battery", |popup| {
        page(popup, Page::Module(Module::BATTERY));
    }),
    ("cpu-loading", |popup| {
        popup.show(Page::Module(Module::CPU));
    }),
    ("options", |popup| {
        popup.show(Page::Options(Module::CPU, None))
    }),
    ("options-profile", |popup| {
        add_profiles(popup);
        add_plugin(popup);
        popup.show(Page::Settings(Some(1)));
        popup.go(Page::Options(PLUGIN, Some(1)));
        popup.change(|settings| settings.interval = Duration::from_secs(5));
    }),
    ("default-style", |popup| {
        popup.show(Page::Settings(None));
        popup.go(Page::DefaultStyle(None));
    }),
    ("default-style-custom", |popup| {
        popup.show(Page::DefaultStyle(None));
        popup.restyle(Target::Default, |style| {
            Preset::Bars.apply(style);
            style.color = Coloring::Levels(Levels::preset(false));
        });
    }),
    ("colors", |popup| {
        add_colors(popup);
        page(popup, Page::Overview);
    }),
    ("style", |popup| {
        popup.show(Page::Options(Module::CPU, None));
        popup.go(Page::Style(Module::CPU, 0, None));
    }),
    // As the layout has it: other parts and a color of its own.
    ("style-custom", |popup| {
        popup.show(Page::Options(Module::CPU, None));
        popup.go(Page::Style(Module::CPU, 0, None));
        popup.restyle(Target::Gauge(Module::CPU, 0), |style| {
            Preset::Pies.apply(style);
            style.bars.label = LabelAt::Above;
            style.color = Coloring::Levels(Levels::preset(false));
        });
    }),
    ("options-custom", |popup| {
        popup.show(Page::Options(Module::CPU, None));
        popup.restyle(Target::Gauge(Module::CPU, 0), |style| {
            style.parts.set(Part::Pie, true);
        });
    }),
    ("style-levels", |popup| {
        add_colors(popup);
        popup.show(Page::Style(Module::BATTERY, 0, None));
    }),
    ("style-network", |popup| {
        popup.show(Page::Style(Module::NETWORK, 0, None));
    }),
    ("options-network", |popup| {
        popup.show(Page::Module(Module::NETWORK));
        popup.go(Page::Options(Module::NETWORK, None));
    }),
    ("options-plugin", |popup| {
        add_plugin(popup);
        popup.show(Page::Options(PLUGIN, None));
    }),
    ("options-usage", |popup| {
        change(popup, |settings| {
            settings.modules.push(settings.choice(USAGE));
        });
        popup.show(Page::Options(USAGE, None));
    }),
    ("usage", |popup| {
        change(popup, |settings| {
            settings.modules.push(settings.choice(USAGE));
        });
        popup.show(Page::Module(USAGE));
        popup.fill(USAGE, usage_data());
    }),
    // One plugin is on, and one that is off stands before it in the order.
    ("settings-plugins", |popup| {
        add_plugin(popup);
        change(popup, |settings| {
            settings.modules.push(settings.choice(USAGE));
            settings.set(USAGE, |c| c.enabled = true);
        });
        popup.show(Page::Settings(None));
    }),
    ("plugins", |popup| {
        add_plugin(popup);
        change(popup, |settings| {
            settings.modules.push(settings.choice(USAGE));
            settings.set(USAGE, |c| c.enabled = true);
        });
        popup.show(Page::Settings(None));
        popup.go(Page::Plugins(None));
    }),
    ("plugins-empty", |popup| {
        popup.show(Page::Plugins(None));
    }),
    ("options-limits", |popup| {
        add_usage(popup);
        popup.show(Page::Options(USAGE, None));
    }),
    ("limit", |popup| {
        add_usage(popup);
        popup.show(Page::Options(USAGE, None));
        popup.go(Page::Limit(USAGE, 0, None));
    }),
    ("limit-style", |popup| {
        add_usage(popup);
        popup.show(Page::Options(USAGE, None));
        popup.go(Page::Limit(USAGE, 1, None));
        popup.go(Page::Style(USAGE, 1, None));
    }),
    ("options-own", |popup| {
        change(popup, |settings| {
            settings.modules.push(settings.choice(OWN));
        });
        popup.show(Page::Options(OWN, None));
    }),
    // The most a plugin can have: six limits and six options.
    ("options-most", |popup| {
        change(popup, |settings| {
            settings.modules.push(settings.choice(MOST));
        });
        popup.show(Page::Options(MOST, None));
    }),
    ("default-style-beside", |popup| {
        popup.show(Page::DefaultStyle(None));
        popup.restyle(Target::Default, |style| {
            style.bars.label = LabelAt::Beside;
            style.bars.order = Order::new(["value", "label", "bar", "chart"]);
        });
    }),
    ("usage-session", |popup| {
        add_usage(popup);
        change(popup, |settings| {
            settings.set(USAGE, |c| c.faces[1].gauge = false);
        });
        popup.show(Page::Module(USAGE));
        popup.fill(USAGE, usage_data());
    }),
    ("alert-own", |popup| {
        alerts(popup, &[85]);
    }),
    // As many chips as there can be, with the widest numbers.
    ("alerts-two-own", |popup| {
        alerts(popup, &[10, 80, 99]);
    }),
    ("alert-field", |popup| {
        alerts(popup, &[90]);
        popup.type_into(Field::Level(Module::CPU, 0), None);
    }),
    ("step-field", |popup| {
        popup.show(Page::Style(Module::BATTERY, 0, None));
        let target = Target::Gauge(Module::BATTERY, 0);
        popup.restyle(target, |style| {
            style.color = Coloring::Levels(Levels::preset(true));
        });
        popup.type_into(Field::Step(target, 1), Some(20));
    }),
    ("profile-typed", |popup| {
        add_profiles(popup);
        popup.set_when(Some(1), When::BatteryBelow(99));
        popup.show(Page::Profile(1));
    }),
    ("profile-field", |popup| {
        add_profiles(popup);
        popup.show(Page::Profile(1));
        popup.type_into(Field::Below(1), None);
    }),
    // The widest a typed time can be.
    ("check-typed", |popup| {
        add_usage(popup);
        change(popup, |settings| {
            settings.set(USAGE, |c| c.every = Some(Duration::from_secs(1439 * 60)));
        });
        popup.show(Page::Options(USAGE, None));
    }),
    // Times too wide for four of them.
    ("check-long", |popup| {
        change(popup, |settings| {
            settings.modules.push(settings.choice(SELDOM));
            settings.set(SELDOM, |c| c.every = Some(Duration::from_secs(1439 * 60)));
        });
        popup.show(Page::Options(SELDOM, None));
    }),
    ("check-field", |popup| {
        add_usage(popup);
        popup.show(Page::Options(USAGE, None));
        popup.type_into(Field::Every(USAGE), None);
    }),
    ("consent", |popup| {
        add_shared(popup, &[&LINKED]);
        popup.show(Page::Plugins(None));
        popup.go(Page::Consent(ROUTER, None));
    }),
    ("consent-changed", |popup| {
        add_shared(popup, &[&LINKED]);
        popup.plugins[0].changed = true;
        popup.show(Page::Plugins(None));
        popup.go(Page::Consent(ROUTER, None));
    }),
    ("consent-by-hand", |popup| {
        add_plugin(popup);
        popup.show(Page::Plugins(None));
        popup.go(Page::Consent(PLUGIN, None));
    }),
    // The longest command, link and names, for a profile.
    ("consent-longest", |popup| {
        add_shared(popup, &[&LONGEST]);
        add_profiles(popup);
        popup.show(Page::Plugin(LONGEST.folder, Some(1)));
        popup.go(Page::Consent(LONG, Some(1)));
    }),
    ("plugin", |popup| {
        add_shared(popup, &[&LINKED]);
        popup.show(Page::Plugins(None));
        popup.go(Page::Plugin(LINKED.folder, None));
    }),
    ("plugin-longest", |popup| {
        add_shared(popup, &[&LONGEST]);
        add_profiles(popup);
        popup.plugins[0].changed = true;
        popup.show(Page::Plugins(Some(1)));
        popup.go(Page::Plugin(LONGEST.folder, Some(1)));
    }),
    ("plugin-by-hand", |popup| {
        add_shared(popup, &[&OWN_LOOKS]);
        popup.show(Page::Plugins(None));
        popup.go(Page::Plugin(OWN_LOOKS.folder, None));
    }),
    ("plugin-updating", |popup| {
        add_shared(popup, &[&LINKED]);
        popup.show(Page::Plugin(LINKED.folder, None));
        popup.job = Some(Job::Update(LINKED.folder));
    }),
    ("plugin-remove", |popup| {
        add_shared(popup, &[&LINKED]);
        popup.show(Page::Plugin(LINKED.folder, None));
        popup.confirming = Some(Ending::Remove);
    }),
    ("plugin-note", |popup| {
        add_shared(popup, &[&LINKED]);
        popup.show(Page::Plugin(LINKED.folder, None));
        let note = "Updated to v1.3 (bbbbbbb). It is off until you turn it on again.";
        popup.note = Some((Some(LINKED.folder), note.into()));
    }),
    ("plugins-shared", |popup| {
        add_plugin(popup);
        add_shared(popup, &[&LINKED, &LONGEST, &OWN_LOOKS]);
        change(popup, |settings| {
            settings.modules.push(settings.choice(USAGE));
            settings.set(USAGE, |c| c.enabled = true);
            settings.set(ROUTER, |c| c.enabled = true);
        });
        popup.show(Page::Settings(None));
        popup.go(Page::Plugins(None));
    }),
    ("plugins-link", |popup| {
        add_plugin(popup);
        popup.show(Page::Plugins(None));
        popup.ask_for_link();
    }),
    ("plugins-adding", |popup| {
        add_plugin(popup);
        popup.show(Page::Plugins(None));
        popup.ask_for_link();
        popup.job = Some(Job::Add);
    }),
    ("plugins-link-note", |popup| {
        popup.show(Page::Plugins(None));
        popup.ask_for_link();
        popup.link = TextEdit::new("https://github.com/alice/all-of-my-plugins/tree/main/weather");
        let note = "GitHub has no public repo there with a branch or tag main";
        popup.note = Some((None, note.into()));
    }),
    ("default-style-shared", |popup| {
        add_shared(popup, &[&LINKED, &LONGEST]);
        popup.show(Page::DefaultStyle(None));
        let neon = popup.plugins[0].styles[0].values;
        popup.restyle(Target::Default, |style| neon.apply(style));
    }),
    // One that has only styles.
    ("plugin-looks", |popup| {
        add_shared(popup, &[&OWN_LOOKS]);
        popup.plugins[0].added = LINKED.plugin().added;
        popup.show(Page::Plugin(OWN_LOOKS.folder, None));
    }),
    ("icons-overview", icons::overview),
    ("icons-settings", icons::settings),
    ("icons-plugins", icons::plugins),
    ("updates", |popup| updates::page(popup, Phase::Idle, false)),
    ("updates-looking", |popup| {
        updates::page(popup, Phase::Looking, false);
    }),
    ("updates-current", |popup| {
        updates::page(popup, Phase::UpToDate, false);
        popup.flip_update_checks();
    }),
    ("updates-unchecked", |popup| {
        updates::page(popup, Phase::Unchecked, false);
    }),
    ("updates-newer", |popup| {
        updates::page(popup, Phase::Idle, true)
    }),
    ("updates-installing", |popup| {
        updates::page(popup, Phase::Installing, true);
    }),
    ("updates-not-installed", |popup| {
        updates::page(popup, Phase::NotInstalled, true);
    }),
    ("updates-elsewhere", |popup| {
        updates::page(popup, Phase::Elsewhere, true);
    }),
    ("updates-settings", |popup| {
        updates::add(popup, Phase::Idle, true);
        popup.show(Page::Settings(None));
    }),
    ("updates-overview", |popup| {
        updates::add(popup, Phase::Idle, true);
        page(popup, Page::Overview);
    }),
    ("updates-overview-empty", |popup| {
        updates::add(popup, Phase::NotInstalled, true);
        change(popup, |settings| settings.modules.clear());
        popup.show(Page::Overview);
    }),
];

/// The CPU's page with these levels on.
fn alerts(popup: &mut Popup, levels: &[u8]) {
    popup.show(Page::Options(Module::CPU, None));
    popup.change(|settings| {
        settings.set(Module::CPU, |c| c.faces[0].alerts.set(90, true));
    });
    for level in levels {
        crate::alert_row::add_level(popup, (Module::CPU, 0), u64::from(*level));
    }
}

const LENGTH: usize = 61;
const ORANGE: Color = Color::Named(Swatch::Orange);

static PLUGIN_INFO: Info = Info {
    key: "plugin.weather",
    name: "Weather in a rather long place",
    label: "WX",
    enabled: false,
    parts: &[Part::Label, Part::Value],
    default_parts: &[Part::Label, Part::Value],
    command: Some("./weather.sh --place 'somewhere with quite a long name'"),
    ..Info::PERCENT
};
const PLUGIN: Module = Module::new(&PLUGIN_INFO);

const fn alert() -> Option<Alert> {
    Some(Alert {
        limits: &[80, 90, 95],
        below: false,
        title: "It is high",
        text: "At {}.",
    })
}

static USAGE_INFO: Info = Info {
    key: "plugin.claude",
    name: "Claude",
    label: "CLD",
    enabled: false,
    command: Some("sysbeat usage claude"),
    customize: Some("claude"),
    every: Some(Duration::from_secs(900)),
    shortest: Duration::from_secs(300),
    alert: alert(),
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
    ..Info::PERCENT
};
const USAGE: Module = Module::new(&USAGE_INFO);

static SELDOM_INFO: Info = Info {
    key: "plugin.seldom",
    name: "Seldom",
    label: "SLD",
    enabled: false,
    command: Some("./seldom.sh"),
    every: Some(Duration::from_secs(5000)),
    ..Info::PERCENT
};
const SELDOM: Module = Module::new(&SELDOM_INFO);

const fn switch(id: &'static str, name: &'static str) -> OptionInfo {
    OptionInfo {
        id,
        name,
        choices: &[],
        default: 1,
    }
}

static MOST_INFO: Info = Info {
    key: "plugin.most",
    name: "Everything",
    label: "ALL",
    enabled: false,
    command: Some("./everything.sh --with a rather long list of arguments to show"),
    every: Some(Duration::from_secs(10)),
    alert: alert(),
    bars: &[
        BarInfo::new("a", "Gemini 5h"),
        BarInfo::new("b", "Gemini week"),
        BarInfo::new("c", "Claude 5h"),
        BarInfo::new("d", "Claude week"),
        BarInfo::new("e", "Fable"),
        BarInfo::new("f", "Month"),
    ],
    options: &[
        switch("a", "First"),
        switch("b", "Second"),
        switch("c", "Third"),
        switch("d", "Fourth"),
        switch("e", "Fifth"),
        switch("f", "Sixth"),
    ],
    ..Info::PERCENT
};
const MOST: Module = Module::new(&MOST_INFO);

/// A plugin with options of its own, one of them too wide to stand beside its name.
static OWN_INFO: Info = Info {
    key: "plugin.forecast",
    name: "Forecast",
    label: "FC",
    enabled: false,
    command: Some("./forecast.sh"),
    every: Some(Duration::from_secs(60)),
    options: &[
        OptionInfo {
            id: "rain",
            name: "Show rain",
            choices: &[],
            default: 1,
        },
        OptionInfo {
            id: "unit",
            name: "Unit",
            choices: &[("c", "°C"), ("f", "°F")],
            default: 0,
        },
        OptionInfo {
            id: "range",
            name: "Show the forecast for",
            choices: &[("h", "Hour"), ("d", "Day"), ("w", "Week"), ("m", "Month")],
            default: 1,
        },
    ],
    ..Info::PERCENT
};
const OWN: Module = Module::new(&OWN_INFO);

fn usage_data() -> Data {
    let limit = |name: &str, text: &str, percent| Line::Level {
        name: name.to_owned(),
        text: text.to_owned(),
        percent: Some(percent),
    };
    let mut data = Data::new(LENGTH);
    data.reading = Reading {
        bars: vec![Some(15.0), Some(46.0), Some(2.0)],
        detail: Some("Week (all models)".to_owned()),
        ..Reading::percent(Some(46.0))
    };
    data.history.push(&data.reading);
    data.details = Some(vec![
        limit("Session", "15%, resets Dec 30 at 6:10am", 15.0),
        limit("Week (all models)", "46%, resets Jan 3 at 1am", 46.0),
        limit("Claude and GPT week", "2%, resets in 3 d 4 h", 2.0),
    ]);
    data
}

fn change(popup: &mut Popup, change: fn(&mut Settings)) {
    popup.change(change);
}

/// A plugin with limits that is on.
fn add_usage(popup: &mut Popup) {
    change(popup, |settings| {
        settings.modules.push(settings.choice(USAGE));
        settings.set(USAGE, |c| c.enabled = true);
    });
}

fn add_plugin(popup: &mut Popup) {
    change(popup, |settings| {
        settings.modules.push(settings.choice(PLUGIN));
    });
}

/// One color, and by level both ways.
fn add_colors(popup: &mut Popup) {
    change(popup, |settings| {
        let green = Coloring::One(Color::Named(Swatch::Green));
        let rising = Levels::new(&[(0, Color::Named(Swatch::Teal)), (60, ORANGE)]);
        let falling = Coloring::Levels(Levels::preset(true));
        let own = |module| Target::Gauge(module, 0);
        settings.restyle(own(Module::CPU), |style| style.color = green);
        settings.restyle(own(Module::MEMORY), |style| {
            style.color = rising.map_or(style.color, Coloring::Levels);
        });
        settings.restyle(own(Module::BATTERY), |style| style.color = falling);
    });
}

/// Three, of which the last is in use.
fn add_profiles(popup: &mut Popup) {
    for _ in 0..3 {
        popup.add_profile();
    }
    popup.set_when(Some(1), When::BatteryBelow(20));
    popup.profiles.rename(Some(1), "A name as long as it gets");
    popup.set_when(Some(2), When::Picked);
    popup.set_when(Some(3), When::OnBattery);
    let facts = crate::facts::Facts {
        on_battery: Some(60),
        external_display: false,
    };
    popup.learn(facts);
}

/// A page after two minutes of load.
fn page(popup: &mut Popup, page: Page) {
    popup.show(page);
    for module in Module::BUILT_IN {
        let mut data = Data::new(LENGTH);
        for i in 0..LENGTH {
            data.reading = reading(module, i as f32);
            data.history.push(&data.reading);
        }
        data.details = Some(details(module));
        popup.fill(module, data);
    }
}

fn reading(module: Module, t: f32) -> Reading {
    let wave = (t * 0.35).sin() * 22.0 + (t * 0.9).cos() * 11.0;
    let burst = (t * 0.2).sin().max(0.0);
    let level = |percent: f32, detail: &str| Reading {
        detail: Some(detail.to_owned()),
        ..Reading::percent(Some(percent))
    };
    match module.key {
        "cpu" => Reading::percent(Some(48.0 + wave)),
        "gpu" => Reading::percent(Some(30.0 - wave / 2.0)),
        "memory" => level(62.5 + t / 5.0, "11.9 of 16 GB"),
        "network" => Reading {
            levels: [Some(burst * 9e6 + 2e5), Some(wave.abs() * 6e4)],
            ..Reading::default()
        },
        "disk" => Reading {
            note: Some("Read 12.4 MB/s   Write 2.3 MB/s".to_owned()),
            ..level(63.2, "312 of 494 GB")
        },
        _ => level(80.0, "1 h 20 min to full"),
    }
}

fn details(module: Module) -> Vec<Line> {
    const LONG: &str = "Google Chrome Helper (Renderer) with a long name";
    let facts = |facts: &[(&str, &str)]| -> Vec<Line> {
        let facts = facts.iter();
        facts
            .map(|(name, value)| Line::fact(*name, Some((*value).to_owned())))
            .collect()
    };
    let drive = |name: &str, text: &str, percent| Line::Level {
        name: name.to_owned(),
        text: text.to_owned(),
        percent: Some(percent),
    };
    let caption = |text: &str| vec![Line::Caption(text.to_owned())];
    let processes = |values: [&str; 5]| {
        let names = [LONG, "WindowServer", "rustc", "Finder", "Calendar"];
        let list: Vec<_> = names.into_iter().zip(values).collect();
        [caption("Top processes"), facts(&list)].concat()
    };
    match module.key {
        "cpu" => [
            vec![Line::Bars(vec![
                82.0, 64.0, 71.0, 38.0, 22.0, 9.0, 4.0, 0.0,
            ])],
            // Windows has no load average.
            facts(
                &[("Load average", "3.42  2.87  2.51"), ("Up for", "3 d 4 h")]
                    [usize::from(cfg!(windows))..],
            ),
            processes(["136.5%", "24.6%", "18.0%", "1.4%", "0.0%"]),
        ]
        .concat(),
        "memory" => [
            facts(&[
                ("App", "6.2 GB"),
                ("Wired", "2.2 GB"),
                ("Compressed", "1.2 GB"),
                ("Cached files", "3.8 GB"),
            ]),
            processes(["2.4 GB", "412 MB", "1.2 GB", "116 MB", "82 MB"]),
        ]
        .concat(),
        "network" => facts(&[
            ("Total download", "74.5 GB"),
            ("Total upload", "36.1 GB"),
            ("Connection", "Wi-Fi (en0)"),
            ("Latency", "24 ms"),
            ("Local IP", "192.168.1.23"),
            ("Public IP", "203.0.113.47"),
        ]),
        "disk" => [
            caption("Drives"),
            vec![
                drive("Macintosh HD", "182 GB free", 63.2),
                drive("A backup drive with quite a long name", "130 GB free", 93.5),
            ],
        ]
        .concat(),
        "battery" => facts(&[
            ("Health", "85%"),
            ("Charge cycles", "276"),
            ("Power", "+32.4 W"),
        ]),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use sysbeat_core::Flags;

    use super::*;

    #[test]
    fn scenes_have_the_lines_of_the_real_panels() {
        for module in Module::BUILT_IN {
            let on: Flags = (0..module.toggles.len()).collect();
            let kinds = |lines: Vec<Line>| {
                let kinds = lines.iter().map(std::mem::discriminant);
                kinds.collect::<Vec<_>>()
            };
            let outline = kinds((module.outline)(on));
            assert!(kinds(details(module)).starts_with(&outline), "{module:?}");
        }
    }
}
