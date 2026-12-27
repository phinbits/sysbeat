//! Fixed states for snapshots: `--snap popup.png --scene busy`.

use sysbeat_core::{Info, Line, Module, Part, Reading};

use crate::monitor::Data;
use crate::popup::{Page, Popup};
use crate::profiles::When;
use crate::settings::Settings;

type Scene = (&'static str, fn(&mut Popup));

pub const ALL: [Scene; 23] = [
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
        popup.change(|settings| settings.interval = std::time::Duration::from_secs(5));
    }),
    ("bars", |popup| {
        popup.show(Page::Settings(None));
        popup.go(Page::Bars(None));
    }),
    ("bars-no-box", |popup| {
        popup.show(Page::Bars(None));
        popup.change(|settings| {
            settings.bars.backing = sysbeat_core::Backing::Nothing;
            settings.show_only_bars(true);
        });
    }),
    ("options-network", |popup| {
        popup.show(Page::Module(Module::NETWORK));
        popup.go(Page::Options(Module::NETWORK, None));
    }),
    ("options-plugin", |popup| {
        add_plugin(popup);
        popup.show(Page::Options(PLUGIN, None));
    }),
];

const LENGTH: usize = 61;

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

fn change(popup: &mut Popup, change: fn(&mut Settings)) {
    popup.change(change);
}

fn add_plugin(popup: &mut Popup) {
    change(popup, |settings| {
        settings.modules.push(settings.choice(PLUGIN));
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
