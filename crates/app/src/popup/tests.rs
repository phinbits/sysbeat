use rune::prefs::Prefs;
use rune::{Env, Runtime};
use sysbeat_core::Part;

use super::*;
use crate::controls::ROW;
use crate::{popup_app, scenes};

fn runtime(scene: &str) -> Runtime<Popup> {
    let monitor = Monitor::new(Settings::new(&Module::BUILT_IN));
    let profiles = || Profiles::load(Prefs::memory(), &Module::BUILT_IN);
    let handle = popup_app(monitor.clone(), profiles()).handle();
    let mut popup = Popup::new(monitor, profiles(), handle);
    let scene = scenes::ALL.iter().find(|(name, _)| *name == scene);
    scene.unwrap().1(&mut popup);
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

#[test]
fn the_window_is_placed_by_the_height_it_will_have() {
    for (scene, _) in scenes::ALL {
        // Its note comes after the window opened.
        if scene == "settings-unsaved" {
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
    for key in ["Label", "Value", "Bar", "90%", "Always", "Show in overview"] {
        press(&mut runtime, key);
    }
    press(&mut runtime, "Top processes");
    let choice = saved(&runtime).choice(Module::CPU);
    let parts = Part::ALL.map(|p| choice.parts.has(p));
    assert_eq!(parts, [false, false, true, false], "the last can't be off");
    assert_eq!((choice.limit, choice.always), (Some(90), true));
    assert!(!choice.overview && !choice.toggles.has(0usize));
    press(&mut runtime, "Off");
    assert_eq!(saved(&runtime).choice(Module::CPU).limit, None);
    press(&mut runtime, "back");
    assert_eq!(runtime.state.page, Page::Settings(None));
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
fn only_bars_turns_the_text_off_and_on_everywhere() {
    let mut runtime = runtime("settings");
    press(&mut runtime, "Bars");
    press(&mut runtime, "Show only bars");
    let parts = |runtime: &Runtime<Popup>, module| {
        let choice = saved(runtime).choice(module);
        Part::ALL.map(|p| choice.parts.has(p))
    };
    let only_bar = [false, false, true, false];
    assert_eq!(parts(&runtime, Module::CPU), only_bar);
    assert_eq!(
        parts(&runtime, Module::NETWORK),
        [false, true, false, false]
    );
    press(&mut runtime, "Show labels and numbers too");
    assert_eq!(parts(&runtime, Module::CPU), [true, true, true, false]);
}

#[test]
fn a_title_is_centered_until_it_would_cover_the_way_back() {
    let rects = |scene| {
        let runtime = runtime(scene);
        ["back", "title"].map(|key| runtime.presented(key).unwrap().0)
    };
    for scene in ["settings", "bars", "profiles", "options-network"] {
        let [_, title] = rects(scene);
        let center = title[0] + title[2] / 2.0;
        assert!((center - WIDTH / 2.0).abs() < 1.0, "{scene}: {center}");
    }
    let [back, title] = rects("options-profile");
    assert!(title[0] >= back[0] + back[2]);
    assert!(title[0] + title[2] <= WIDTH - EDGE);
}

#[test]
fn a_plugin_shows_its_command_before_it_is_turned_on() {
    let mut runtime = runtime("settings");
    let choice = |runtime: &Runtime<Popup>| *runtime.state.settings.modules.last().unwrap();
    let plugin = choice(&runtime).module;
    press(&mut runtime, "enable-plugin.weather");
    assert_eq!(runtime.state.page, Page::Options(plugin, None));
    assert!(!choice(&runtime).enabled);
    press(&mut runtime, "Enabled");
    assert!(choice(&runtime).enabled);
    press(&mut runtime, "back");
    press(&mut runtime, "enable-plugin.weather");
    assert!(!choice(&runtime).enabled, "off at once");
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
