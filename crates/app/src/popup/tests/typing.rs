//! The small number field, and what it sets.

use rune::{Key, KeyEvent};
use sysbeat_core::Coloring;

use super::*;
use crate::profiles::When;

fn key(runtime: &mut Runtime<Popup>, key: Key) {
    runtime.key(KeyEvent {
        key,
        mods: Default::default(),
    });
    runtime.frame(1.0 / 60.0);
}

/// Types into the field that is open, over what it has.
fn typed(runtime: &mut Runtime<Popup>, text: &str) {
    for letter in text.chars() {
        key(runtime, Key::Text(letter.to_string()));
    }
}

fn enter(runtime: &mut Runtime<Popup>, opener: &str, text: &str) {
    press(runtime, opener);
    typed(runtime, text);
    key(runtime, Key::Enter);
    assert_eq!(runtime.state.typing, None, "{opener} {text}");
}

fn levels(runtime: &Runtime<Popup>) -> Vec<u8> {
    let alerts = saved(runtime).choice(Module::CPU).faces[0].alerts;
    alerts.iter().collect()
}

#[test]
fn typed_alert_levels_get_chips_of_their_own_until_switched_off() {
    let mut runtime = runtime("options");
    enter(&mut runtime, "+", "85");
    press(&mut runtime, "90%");
    assert_eq!(levels(&runtime), [85, 90]);
    let left = |runtime: &Runtime<Popup>, key| runtime.find(key).unwrap().0;
    assert!(left(&runtime, "80%") < left(&runtime, "85%"), "sorted");
    assert!(left(&runtime, "85%") < left(&runtime, "90%"), "sorted");
    enter(&mut runtime, "+", "0");
    assert_eq!(levels(&runtime), [1, 85, 90], "the nearest there is");
    assert!(runtime.find("+").is_none(), "two of the user's own");
    press(&mut runtime, "85%");
    assert!(runtime.find("85%").is_none());
    enter(&mut runtime, "+", "200");
    assert_eq!(levels(&runtime), [1, 90, 99]);
    press(&mut runtime, "1%");
    enter(&mut runtime, "+", "80");
    assert_eq!(levels(&runtime), [80, 90, 99], "one there is turns on");
}

#[test]
fn escape_or_nothing_typed_leaves_all_as_it_was() {
    let mut runtime = runtime("options");
    press(&mut runtime, "+");
    typed(&mut runtime, "85");
    key(&mut runtime, Key::Escape);
    assert_eq!((runtime.state.typing, levels(&runtime)), (None, Vec::new()));
    assert_eq!(runtime.state.page, Page::Options(Module::CPU, None));
    assert!(runtime.find("+").is_some(), "the popup stays open");
    for text in ["", "8.5", "-3"] {
        enter(&mut runtime, "+", text);
        assert_eq!(levels(&runtime), Vec::<u8>::new(), "{text:?}");
    }
}

#[test]
fn leaving_the_field_takes_what_is_typed() {
    let mut runtime = runtime("options");
    press(&mut runtime, "+");
    typed(&mut runtime, "85");
    press(&mut runtime, "Always");
    assert_eq!(levels(&runtime), [85]);
    press(&mut runtime, "+");
    typed(&mut runtime, "70");
    runtime.state.back();
    assert_eq!(levels(&runtime), [70, 85], "also with the page");
}

#[test]
fn no_row_of_choices_or_chips_leaves_the_popup() {
    for (scene, _) in scenes::ALL {
        let runtime = runtime(scene);
        let elements = runtime.elements();
        for element in &elements {
            if ["segmented", "segment", "switch", "textbox"].contains(&element.role) {
                let [x, _, width, _] = element.rect;
                let name = &element.accessible_name;
                assert!(
                    x >= 0.0 && x + width <= WIDTH - EDGE + 2.0,
                    "{scene}: {name:?}"
                );
            }
        }
    }
}

#[test]
fn the_field_says_what_its_number_is_for() {
    let mut runtime = runtime("options");
    press(&mut runtime, "+");
    let elements = runtime.elements().into_iter();
    let mut names = elements.filter_map(|e| e.accessible_name);
    assert!(names.any(|name| name == "Another alert level, in percent"));
}

#[test]
fn a_step_of_by_level_is_typed_and_cannot_pass_the_other() {
    let mut runtime = runtime("default-style-custom");
    let steps = |runtime: &Runtime<Popup>| {
        let Coloring::Levels(levels) = saved(runtime).style.color else {
            panic!("not by level");
        };
        levels.steps().iter().map(|s| s.0).collect::<Vec<_>>()
    };
    enter(&mut runtime, "step-0", "70");
    assert_eq!(steps(&runtime), [70, 90]);
    enter(&mut runtime, "step-0", "95");
    assert_eq!(steps(&runtime), [89, 90]);
    enter(&mut runtime, "step-1", "3");
    assert_eq!(steps(&runtime), [89, 90]);
    enter(&mut runtime, "step-1", "500");
    assert_eq!(steps(&runtime), [89, 100]);
}

#[test]
fn a_gauge_s_own_step_is_marked_and_the_battery_s_goes_down() {
    let mut runtime = runtime("style");
    press(&mut runtime, "By level");
    let own = |runtime: &Runtime<Popup>| saved(runtime).choice(Module::CPU).faces[0].own.color;
    enter(&mut runtime, "step-1", "97");
    assert!(own(&runtime).is_some());
    press(&mut runtime, "Reset to default");
    assert_eq!(own(&runtime), None);

    let mut runtime = self::runtime("style-levels");
    // Orange at 20%, red at 10%.
    enter(&mut runtime, "step-0", "50");
    let target = Target::Gauge(Module::BATTERY, 0);
    let Coloring::Levels(levels) = saved(&runtime).style_of(target).color else {
        panic!("not by level");
    };
    let at: Vec<u8> = levels.steps().iter().map(|s| s.0).collect();
    assert_eq!(at, [19, 20], "below the other");
}

#[test]
fn a_profile_s_battery_level_can_be_typed() {
    let mut runtime = runtime("profile");
    let when = |runtime: &Runtime<Popup>| runtime.state.profiles.get(Some(1)).unwrap().when;
    enter(&mut runtime, "Other", "15");
    assert_eq!(when(&runtime), When::BatteryBelow(15));
    assert!(runtime.find("Other").is_none(), "it shows the number");
    enter(&mut runtime, "15%", "150");
    assert_eq!(when(&runtime), When::BatteryBelow(99));
    press(&mut runtime, "30%");
    assert!(runtime.find("Other").is_some());
}

#[test]
fn a_typed_check_time_is_held_to_what_the_plugin_allows() {
    let mut runtime = runtime("options-limits");
    let every = |runtime: &Runtime<Popup>| {
        let usage = runtime.state.settings.modules.last().unwrap();
        usage.every.map(|every| every.as_secs() / 60)
    };
    enter(&mut runtime, "Other", "45");
    assert_eq!(every(&runtime), Some(45));
    enter(&mut runtime, "45m", "1");
    assert_eq!(every(&runtime), Some(5));
    enter(&mut runtime, "Other", "9999");
    assert_eq!(every(&runtime), Some(1440));
    enter(&mut runtime, "24h", "15");
    assert_eq!(every(&runtime), None, "as the plugin says");
}

#[test]
fn opening_the_time_field_changes_nothing() {
    let mut popup = runtime("options-limits").state;
    let usage = popup.settings.modules.last().unwrap().module;
    let odd = Some(Duration::from_secs(400));
    popup.change(|settings| settings.set(usage, |c| c.every = odd));
    let mut runtime = shown(popup);
    press(&mut runtime, "400s");
    press(&mut runtime, "Always");
    assert_eq!(runtime.state.typing, None);
    assert_eq!(saved(&runtime).choice(usage).every, odd);
}
