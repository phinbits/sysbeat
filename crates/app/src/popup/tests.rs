use rune::prefs::Prefs;
use rune::{Env, Runtime};
use sysbeat_core::{AlertAt, BarWidth, Click, Part, strip_width};

use super::*;
use crate::controls::ROW;
use crate::faces::Target;
use crate::{default_style_page, popup_app, scenes};

fn runtime(scene: &str) -> Runtime<Popup> {
    let monitor = Monitor::new(Settings::new(&Module::BUILT_IN));
    let profiles = || Profiles::load(Prefs::memory(), &Module::BUILT_IN);
    let handle = popup_app(monitor.clone(), (profiles(), Vec::new())).handle();
    let mut popup = Popup::new(monitor, (profiles(), Vec::new()), handle);
    let scene = scenes::ALL.iter().find(|(name, _)| *name == scene);
    scene.unwrap().1(&mut popup);
    shown(popup)
}

fn shown(popup: Popup) -> Runtime<Popup> {
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let mut runtime = Runtime::new(popup, view, (WIDTH, 900.0), env);
    runtime.frame(0.0);
    runtime
}

fn press(runtime: &mut Runtime<Popup>, key: &str) {
    let (x, y) = runtime.find(key).unwrap();
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(1.0 / 60.0);
}

/// What the monitor has, which is also what a restart would load.
fn saved(runtime: &Runtime<Popup>) -> Settings {
    let settings = runtime.state.monitor.settings();
    let modules: Vec<Module> = settings.modules.iter().map(|c| c.module).collect();
    let mut by_default = modules.clone();
    by_default.sort_by_key(|m| Module::BUILT_IN.iter().position(|b| b == m));
    assert_eq!(
        Settings::load(&runtime.state.profiles.prefs, &by_default),
        settings
    );
    settings
}

fn enabled(runtime: &Runtime<Popup>) -> Vec<Module> {
    let modules = saved(runtime).modules.into_iter();
    modules.filter(|c| c.enabled).map(|c| c.module).collect()
}

mod plugins;
mod typing;

#[test]
fn the_window_is_placed_by_the_height_it_will_have() {
    for (scene, _) in scenes::ALL {
        // Its note comes after the window opened.
        if scene == "settings-unsaved" || scene.ends_with("-note") {
            continue;
        }
        let runtime = runtime(scene);
        let page = runtime.presented("page").unwrap().0;
        let bottom = page[1] + page[3] + EDGE;
        assert_eq!(bottom, runtime.state.height(), "{scene}");
    }
}

#[test]
fn a_module_that_is_off_is_nowhere_but_in_the_settings() {
    let mut runtime = runtime("settings");
    for module in ["gpu", "disk", "battery", "memory"] {
        press(&mut runtime, &format!("enable-{module}"));
    }
    let mut on = enabled(&runtime);
    on.retain(|m| Module::BUILT_IN.contains(m));
    assert_eq!(on, [Module::CPU, Module::NETWORK]);
    press(&mut runtime, "back");
    assert!(runtime.find("cpu").is_some() && runtime.find("memory").is_none());
    press(&mut runtime, "Settings");
    assert!(runtime.find("memory").is_some());
}

#[test]
fn dragging_a_row_reorders_the_gauges() {
    let mut runtime = runtime("settings");
    let (x, y) = runtime.find("move-network").unwrap();
    runtime.pointer_down(x, y);
    runtime.pointer_move(x, y - 1.5 * ROW);
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.lifted.is_some());
    runtime.pointer_move(x, y - 3.0 * ROW);
    runtime.pointer_up(x, y - 3.0 * ROW);
    runtime.frame(2.0 / 60.0);
    assert_eq!(runtime.state.lifted, None);
    let expected = [Module::NETWORK, Module::CPU, Module::GPU, Module::MEMORY];
    assert_eq!(enabled(&runtime)[..4], expected);
}

#[test]
fn options_change_one_module() {
    let mut runtime = runtime("settings");
    press(&mut runtime, "cpu");
    assert_eq!(runtime.state.page, Page::Options(Module::CPU, None));
    for key in ["90%", "Always", "Show in overview", "Top processes"] {
        press(&mut runtime, key);
    }
    let choice = saved(&runtime).choice(Module::CPU);
    assert_eq!(
        (choice.faces[0].alerts, choice.always),
        (AlertAt::from_iter([90]), true)
    );
    assert!(!choice.overview && !choice.toggles.has(0usize));
    press(&mut runtime, "90%");
    let alerts = saved(&runtime).choice(Module::CPU).faces[0].alerts;
    assert!(alerts.is_empty());
    press(&mut runtime, "back");
    assert_eq!(runtime.state.page, Page::Settings(None));
}

fn parts(runtime: &Runtime<Popup>, module: Module) -> [bool; 5] {
    let style = saved(runtime).style_of(Target::Gauge(module, 0));
    Part::ALL.map(|p| style.parts.has(p))
}

#[test]
fn a_module_s_style_keeps_only_what_was_changed() {
    let mut runtime = runtime("style");
    assert!(runtime.find("Reset to default").is_none());
    for key in ["part-label", "part-value", "part-bar", "Wide"] {
        press(&mut runtime, key);
    }
    let only_bar = [false, false, true, false, false];
    assert_eq!(
        parts(&runtime, Module::CPU),
        only_bar,
        "the last can't be off"
    );
    let own = saved(&runtime).choice(Module::CPU).faces[0].own;
    assert!(own.parts.is_some() && own.width.is_some() && own.color.is_none());
    press(&mut runtime, "Reset to default");
    assert!(!saved(&runtime).choice(Module::CPU).faces[0].own.any());
    assert!(runtime.find("Reset to default").is_none());
    assert_eq!(
        parts(&runtime, Module::CPU),
        [true, true, true, false, false]
    );
    press(&mut runtime, "back");
    assert_eq!(runtime.state.page, Page::Options(Module::CPU, None));
}

#[test]
fn a_profile_can_follow_the_default_where_normal_has_its_own() {
    let mut runtime = runtime("style");
    press(&mut runtime, "Wide");
    let popup = &mut runtime.state;
    let who = Some(popup.profiles.add());
    let target = Target::Gauge(Module::CPU, 0);
    popup.profiles.change(who, |settings| {
        settings.restyle(target, |style| style.bars.width = BarWidth::Medium);
    });
    popup.profiles.save().unwrap();
    let width = |who| popup.profiles.settings(who).style_of(target).bars.width;
    assert_eq!(
        [width(None), width(who)],
        [BarWidth::Wide, BarWidth::Medium]
    );
    let prefs = std::mem::replace(&mut popup.profiles.prefs, Prefs::memory());
    let loaded = Profiles::load(prefs, &Module::BUILT_IN);
    let own = |who| loaded.settings(who).choice(Module::CPU).faces[0].own;
    assert!(own(None).width.is_some() && own(who).width.is_none());
}

#[test]
fn a_look_changes_the_default_and_names_itself_on_the_settings_page() {
    let mut runtime = runtime("settings");
    press(&mut runtime, "Default style");
    press(&mut runtime, "Bars");
    let only_bar = [false, false, true, false, false];
    assert_eq!(parts(&runtime, Module::CPU), only_bar);
    let network = [false, true, false, false, false];
    assert_eq!(parts(&runtime, Module::NETWORK), network);
    assert_eq!(default_style_page::summary(&runtime.state), "Bars");
    press(&mut runtime, "part-chart");
    assert_eq!(default_style_page::summary(&runtime.state), "Custom");
    press(&mut runtime, "Standard");
    let usual = [true, true, true, false, false];
    assert_eq!(parts(&runtime, Module::CPU), usual);
}

#[test]
fn a_part_dragged_with_the_label_above_takes_its_neighbour_along() {
    let mut runtime = runtime("default-style");
    let (x, y) = runtime.find("move-order-label").unwrap();
    runtime.pointer_down(x, y);
    runtime.pointer_move(x, y + 2.0 * ROW);
    runtime.pointer_up(x, y + 2.0 * ROW);
    runtime.frame(1.0 / 60.0);
    let order = saved(&runtime).style.bars.order.parts();
    assert_eq!(order[..3], [Part::Bar, Part::Label, Part::Value]);
}

#[test]
fn pages_lead_to_each_other_and_back() {
    let mut runtime = runtime("busy");
    press(&mut runtime, "memory");
    assert_eq!(runtime.state.page, Page::Module(Module::MEMORY));
    press(&mut runtime, "Options");
    assert_eq!(runtime.state.page, Page::Options(Module::MEMORY, None));
    press(&mut runtime, "back");
    assert_eq!(runtime.state.page, Page::Module(Module::MEMORY));
    press(&mut runtime, "back");
    assert_eq!(runtime.state.page, Page::Overview);
    press(&mut runtime, "Settings");
    press(&mut runtime, "5 s");
    let interval = runtime.state.settings.interval;
    assert_eq!(interval, Duration::from_secs(5));
    press(&mut runtime, "back");
    assert_eq!(runtime.state.page, Page::Overview);
}

#[test]
fn a_module_without_a_panel_leads_to_the_overview() {
    let mut runtime = runtime("busy");
    let popup = &mut runtime.state;
    assert_eq!(popup.page_of(None), Page::Overview);
    let panel = Page::Module(Module::CPU);
    assert_eq!(popup.page_of(Some(Module::CPU)), panel);
    popup.change(|settings| settings.set(Module::CPU, |c| c.panel = false));
    assert_eq!(popup.page_of(Some(Module::CPU)), Page::Overview);
    runtime.frame(1.0);
    press(&mut runtime, "cpu");
    assert_eq!(runtime.state.page, Page::Overview);
}

#[test]
fn a_profile_is_made_and_changes_only_itself() {
    let mut runtime = runtime("busy");
    for key in ["Settings", "Profile", "Add profile"] {
        press(&mut runtime, key);
    }
    assert_eq!(runtime.state.page, Page::Profile(1));
    for key in ["picked", "Its settings", "5 s", "enable-gpu", "cpu", "90%"] {
        press(&mut runtime, key);
    }
    let popup = &runtime.state;
    assert_eq!(popup.page, Page::Options(Module::CPU, Some(1)));
    assert_eq!(popup.settings, Settings::new(&Module::BUILT_IN));
    assert_eq!(popup.profiles.get(Some(1)).unwrap().len(), 3);
    for key in ["back", "back", "back", "pick-1"] {
        press(&mut runtime, key);
    }
    let used = runtime.state.monitor.settings();
    assert_eq!(used.interval, Duration::from_secs(5));
    assert!(!used.choice(Module::GPU).enabled);
    press(&mut runtime, "pick-normal");
    let used = runtime.state.monitor.settings();
    assert_eq!(used, Settings::new(&Module::BUILT_IN));
}

#[test]
fn deleting_a_profile_takes_two_presses() {
    let mut runtime = runtime("profiles");
    press(&mut runtime, "edit-3");
    press(&mut runtime, "Delete profile");
    assert_eq!(runtime.state.profiles.list.len(), 3);
    press(&mut runtime, "Delete? Press again");
    assert_eq!(runtime.state.profiles.list.len(), 2);
    assert_eq!(runtime.state.page, Page::Profiles);
    assert_eq!(runtime.state.active, None);
}

#[test]
fn a_change_in_the_overview_s_settings_is_for_the_profile_in_use() {
    let mut runtime = runtime("profile-in-use");
    press(&mut runtime, "Settings");
    assert_eq!(runtime.state.page, Page::Settings(Some(3)));
    press(&mut runtime, "5 s");
    let popup = &runtime.state;
    assert_eq!(popup.settings.interval, Duration::from_secs(5));
    assert_eq!(popup.profiles.normal.interval, Duration::from_secs(2));
}

#[test]
fn a_typed_name_is_kept() {
    let mut runtime = runtime("profiles");
    press(&mut runtime, "edit-3");
    press(&mut runtime, "name");
    runtime.key(KeyEvent {
        key: Key::End,
        mods: Default::default(),
    });
    for typed in [" ", "2"] {
        runtime.key(KeyEvent {
            key: Key::Text(typed.into()),
            mods: Default::default(),
        });
        runtime.frame(1.0 / 60.0);
    }
    assert_eq!(runtime.state.profiles.name(Some(3)), "On battery 2");
}

#[test]
fn a_title_is_centered_until_it_would_cover_the_way_back() {
    let rects = |scene| {
        let runtime = runtime(scene);
        ["back", "title"].map(|key| runtime.presented(key).unwrap().0)
    };
    for scene in ["settings", "default-style", "profiles", "options-network"] {
        let [_, title] = rects(scene);
        let center = title[0] + title[2] / 2.0;
        assert!((center - WIDTH / 2.0).abs() < 1.0, "{scene}: {center}");
    }
    let [back, title] = rects("options-profile");
    assert!(title[0] >= back[0] + back[2]);
    assert!(title[0] + title[2] <= WIDTH - EDGE);
}

#[test]
fn a_plugin_is_only_turned_on_below_its_whole_command() {
    let mut runtime = runtime("settings");
    let choice = |runtime: &Runtime<Popup>| *runtime.state.settings.modules.last().unwrap();
    let plugin = choice(&runtime).module;
    assert!(runtime.find("enable-plugin.weather").is_none(), "it is off");
    press(&mut runtime, "Plugins");
    press(&mut runtime, "enable-plugin.weather");
    assert_eq!(runtime.state.page, Page::Consent(plugin, None));
    press(&mut runtime, "Cancel");
    assert_eq!(runtime.state.page, Page::Plugins(None));
    press(&mut runtime, "plugin.weather");
    press(&mut runtime, "Enabled");
    assert_eq!(runtime.state.page, Page::Consent(plugin, None));
    assert!(!choice(&runtime).enabled);
    press(&mut runtime, "Turn on");
    assert!(choice(&runtime).enabled);
    assert_eq!(runtime.state.page, Page::Options(plugin, None));
    press(&mut runtime, "back");
    press(&mut runtime, "back");
    press(&mut runtime, "enable-plugin.weather");
    assert!(!choice(&runtime).enabled, "off at once");
    assert!(runtime.find("enable-plugin.weather").is_none());
}

#[test]
fn a_row_moves_past_the_plugins_that_are_off() {
    let mut runtime = runtime("settings-plugins");
    let keys = |runtime: &Runtime<Popup>| {
        let modules = runtime.state.settings.modules.iter();
        modules.map(|c| c.module.key).collect::<Vec<_>>()
    };
    let [off, on] = ["plugin.weather", "plugin.claude"];
    assert_eq!(keys(&runtime)[5..], ["battery", off, on]);
    let (x, y) = runtime.find("move-plugin.claude").unwrap();
    runtime.pointer_down(x, y);
    runtime.pointer_move(x, y - ROW);
    runtime.pointer_up(x, y - ROW);
    runtime.frame(1.0 / 60.0);
    // Above Battery, its neighbour in sight. The hidden one keeps its place after Battery.
    assert_eq!(keys(&runtime)[5..], [on, "battery", off]);
    let (x, y) = runtime.find("move-plugin.claude").unwrap();
    runtime.pointer_down(x, y);
    runtime.pointer_move(x, y + ROW);
    runtime.pointer_up(x, y + ROW);
    runtime.frame(2.0 / 60.0);
    assert_eq!(keys(&runtime)[5..], ["battery", on, off]);
}

#[test]
fn nothing_leads_back_to_a_deleted_profile() {
    let mut runtime = runtime("profile-in-use");
    for key in ["Settings", "Profile", "edit-3", "Delete profile"] {
        press(&mut runtime, key);
    }
    press(&mut runtime, "Delete? Press again");
    assert_eq!(runtime.state.page, Page::Profiles);
    press(&mut runtime, "back");
    assert_eq!(runtime.state.page, Page::Overview);
    let normal = runtime.state.profiles.normal.clone();
    let gone = Some(3);
    runtime.state.profiles.change(gone, |s| s.modules.clear());
    assert_eq!(runtime.state.profiles.normal, normal);
}

#[test]
fn each_limit_has_its_switch_its_place_and_its_page() {
    let mut runtime = runtime("options-limits");
    let usage = runtime.state.settings.modules.last().unwrap().module;
    let choice = |runtime: &Runtime<Popup>| runtime.state.settings.choice(usage);
    press(&mut runtime, "gauge-week");
    press(&mut runtime, "gauge-fable");
    assert_eq!(choice(&runtime).shown().collect::<Vec<_>>(), [0, 2]);
    press(&mut runtime, "30m");
    assert_eq!(choice(&runtime).every, Some(Duration::from_secs(1800)));
    press(&mut runtime, "15m");
    assert_eq!(choice(&runtime).every, None, "as the plugin says");
    let (x, y) = runtime.find("move-session").unwrap();
    runtime.pointer_down(x, y);
    runtime.pointer_move(x, y + 2.0 * ROW);
    runtime.pointer_up(x, y + 2.0 * ROW);
    runtime.frame(1.0 / 60.0);
    assert_eq!(choice(&runtime).slots().collect::<Vec<_>>(), [1, 2, 0]);
    press(&mut runtime, "week");
    assert_eq!(runtime.state.page, Page::Limit(usage, 1, None));
    press(&mut runtime, "90%");
    let limits = choice(&runtime).faces.map(|face| face.alerts);
    let at = |levels: &[u8]| AlertAt::from_iter(levels.iter().copied());
    assert_eq!(limits[..3], [at(&[]), at(&[90]), at(&[])]);
    press(&mut runtime, "label-field");
    let typed = |runtime: &mut Runtime<Popup>, key| {
        runtime.key(KeyEvent {
            key,
            mods: Default::default(),
        });
        runtime.frame(1.0 / 60.0);
    };
    typed(&mut runtime, Key::End);
    typed(&mut runtime, Key::Text("W".into()));
    assert_eq!(choice(&runtime).label(1), "W");
    press(&mut runtime, "Style");
    assert_eq!(runtime.state.page, Page::Style(usage, 1, None));
    press(&mut runtime, "part-value");
    assert!(choice(&runtime).faces[1].own.parts.is_some());
    assert_eq!(runtime.state.monitor.settings(), runtime.state.settings);
}

#[test]
fn a_click_on_any_limit_leads_to_the_plugin() {
    let mut runtime = runtime("options-limits");
    let popup = &mut runtime.state;
    let usage = popup.settings.modules.last().unwrap().module;
    let gauges = popup.monitor.gauges();
    let own: Vec<_> = gauges.iter().filter(|g| g.module == usage).collect();
    assert_eq!(own.len(), 2);
    let bounds = [0, 0, (strip_width(&gauges) * 2.0) as i32, 44];
    let click = |from_right| Click::at(bounds[2] - from_right, bounds, (&gauges, 2.0));
    let [week, session] = [click(4), click(40)];
    assert_eq!([week.module, session.module], [Some(usage); 2]);
    assert!(session.anchor[0] < week.anchor[0], "each at its own gauge");
    assert_eq!(popup.page_of(week.module), Page::Module(usage));
}

#[test]
fn a_plugin_s_options_change() {
    let mut own = runtime("options-own");
    for key in ["option-rain", "°F", "Month"] {
        press(&mut own, key);
    }
    let choice = own.state.settings.modules.last().unwrap();
    assert_eq!(choice.options, [0, 1, 3, 0, 0, 0]);
}

#[test]
fn the_whole_command_stands_above_the_button() {
    for scene in [
        "consent",
        "consent-longest",
        "consent-by-hand",
        "consent-changed",
    ] {
        let runtime = runtime(scene);
        let [command, button] = ["command", "Turn on"].map(|key| runtime.presented(key).unwrap().0);
        assert!(command[1] + command[3] <= button[1], "{scene}");
        let Page::Consent(module, _) = runtime.state.page else {
            panic!("{scene}");
        };
        let texts = runtime
            .elements()
            .into_iter()
            .filter_map(|e| e.accessible_name);
        let shown: String = texts.collect::<Vec<_>>().concat();
        assert!(shown.contains(module.command.unwrap()), "{scene}: {shown}");
    }
}

#[test]
fn a_bundled_plugin_is_turned_on_in_the_list() {
    let mut runtime = runtime("plugins");
    let enabled = |runtime: &Runtime<Popup>| runtime.state.settings.modules.last().unwrap().enabled;
    press(&mut runtime, "enable-plugin.claude");
    assert!(!enabled(&runtime));
    press(&mut runtime, "enable-plugin.claude");
    assert!(enabled(&runtime));
    assert_eq!(runtime.state.page, Page::Plugins(None));
}

#[test]
fn choices_below_their_option_s_name_still_say_it() {
    let runtime = runtime("options-own");
    let elements = runtime.elements().into_iter();
    let groups = elements.filter(|e| e.role == "segmented");
    let names: Vec<String> = groups.filter_map(|e| e.accessible_name).collect();
    for option in ["Unit", "Show the forecast for"] {
        assert!(names.iter().any(|name| name == option), "{names:?}");
    }
}

#[test]
fn a_copied_plugin_leaves_the_note_about_a_broken_one() {
    let mut runtime = runtime("plugins");
    let popup = &mut runtime.state;
    popup.plugin_note = Some("Plugin x: name is missing".into());
    popup.note_customize(Ok(()));
    assert_eq!(
        popup.plugin_note.as_deref(),
        Some("Plugin x: name is missing")
    );
    popup.note_customize(Err("no room".into()));
    let note = popup.plugin_note.as_deref();
    assert_eq!(note, Some("Can't customize the plugin: no room"));
}

#[test]
fn only_news_redraws_the_popup() {
    let mut runtime = runtime("busy");
    let popup = &mut runtime.state;
    let mut data = Data::new(3);
    popup.monitor.lock().data.insert(Module::CPU, data.clone());
    assert!(popup.refresh() && !popup.refresh());
    data.reading.levels[0] = Some(1.0);
    popup.monitor.lock().data.insert(Module::CPU, data);
    assert!(popup.refresh());
}
