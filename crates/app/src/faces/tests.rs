use sysbeat_core::{BarInfo, BarWidth, Color, Coloring, Info, Preset, Swatch};

use super::*;

static LIMITS: Info = Info {
    key: "plugin.x",
    name: "X",
    label: "X",
    every: Some(Duration::from_secs(900)),
    bars: &[
        BarInfo::new("session", "Session"),
        BarInfo {
            label: "WK",
            text: false,
            ..BarInfo::new("week", "Week")
        },
        BarInfo {
            on: false,
            ..BarInfo::new("fable", "Fable")
        },
    ],
    ..Info::PERCENT
};
const PLUGIN: Module = Module::new(&LIMITS);
const CPU: Target = Target::Gauge(Module::CPU, 0);
const RED: Coloring = Coloring::One(Color::Named(Swatch::Red));

fn settings() -> Settings {
    Settings::new(&[Module::CPU, PLUGIN])
}

fn own(settings: &Settings) -> Own {
    settings.choice(Module::CPU).faces[0].own
}

#[test]
fn a_gauge_follows_the_default_until_changed_and_after_a_reset() {
    let mut settings = settings();
    settings.restyle(CPU, |s| s.bars.width = BarWidth::Wide);
    settings.restyle(Target::Default, |s| s.color = RED);
    let look = settings.style_of(CPU);
    assert_eq!((look.bars.width, look.color), (BarWidth::Wide, RED));
    settings.restyle(CPU, |s| s.color = Coloring::Plain);
    assert_eq!(
        own(&settings).color,
        Some(Coloring::Plain),
        "none over a color"
    );
    settings.restyle(CPU, |s| s.color = RED);
    assert_eq!(own(&settings).color, None, "as the default again");
    settings.set(Module::CPU, |c| c.faces[0].own = Own::default());
    assert_eq!(settings.style_of(CPU).bars.width, BarWidth::Medium);
}

#[test]
fn a_look_leaves_a_module_s_own_changes() {
    let mut settings = settings();
    settings.restyle(CPU, |s| s.parts.set(Part::Pie, true));
    let changed = own(&settings);
    settings.restyle(Target::Default, |s| Preset::Bars.apply(s));
    assert_eq!(own(&settings), changed);
    assert!(settings.style_of(CPU).parts.has(Part::Pie));
    assert_eq!(Preset::of(&settings.style), Some(Preset::Bars));
}

#[test]
fn something_besides_the_label_stays_on() {
    let mut settings = settings();
    assert!(settings.can_change(CPU, Part::Bar));
    settings.restyle(CPU, |s| s.parts.set(Part::Value, false));
    assert!(!settings.can_change(CPU, Part::Bar));
    assert!(settings.can_change(CPU, Part::Label));
}

#[test]
fn each_bar_is_a_gauge_with_its_own_reading() {
    let mut choice = settings().choice(PLUGIN);
    assert_eq!(choice.shown().collect::<Vec<_>>(), [0, 1]);
    assert_eq!([choice.label(0), choice.label(1)], ["X", "WK"]);
    assert_eq!(PLUGIN.gauge_name(1), "X Week");
    assert_eq!(Module::CPU.gauge_name(0), "CPU");
    let reading = Reading {
        bars: vec![None, Some(40.0), Some(90.0)],
        ..Reading::percent(Some(90.0))
    };
    assert_eq!(choice.lead(&reading), 1);
    assert_eq!(choice.reading(&reading, 1).levels[0], Some(40.0));
    choice.faces[1].gauge = false;
    assert_eq!(choice.lead(&reading), 1, "the first known one");
    assert_eq!(choice.lead(&Reading::default()), 0);
    choice.move_limit(0, 2);
    assert_eq!(choice.slots().collect::<Vec<_>>(), [1, 2, 0]);
}

#[test]
fn a_command_runs_as_often_as_it_says_or_less_up_to_a_day() {
    let minutes = |of: &[u64]| {
        of.iter()
            .map(|m| Duration::from_secs(m * 60))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        settings().choice(PLUGIN).intervals(),
        minutes(&[15, 30, 60, 120])
    );
    static SHORTER: Info = Info {
        every: Some(Duration::from_secs(15 * 60)),
        shortest: Duration::from_secs(5 * 60),
        ..Info::PERCENT
    };
    let choice = Choice::new(Module::new(&SHORTER));
    assert_eq!(choice.intervals(), minutes(&[5, 15, 30, 60]));
    assert!(settings().choice(Module::CPU).intervals().is_empty());
    static SELDOM: Info = Info {
        every: Some(Duration::from_secs(12 * 60 * 60)),
        ..Info::PERCENT
    };
    let choice = Choice::new(Module::new(&SELDOM));
    assert_eq!(choice.intervals(), minutes(&[12 * 60, 24 * 60]));
}
