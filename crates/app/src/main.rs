#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod alert_row;
mod alerts;
mod catalog;
mod chart;
mod chips;
mod color_row;
mod consent_page;
mod controls;
mod default_style_page;
mod downloads;
mod faces;
mod facts;
#[cfg(not(target_os = "macos"))]
mod ico;
mod icons;
mod limit_page;
mod login;
mod migrate;
mod monitor;
mod options_page;
mod own_rows;
mod panel;
mod placement;
mod plugin_page;
mod plugins_page;
mod popup;
mod profiles;
mod profiles_page;
mod reorder;
mod saved;
mod scenes;
mod settings;
mod settings_page;
#[cfg(debug_assertions)]
mod showcase;
mod stats;
mod step_row;
mod style_page;
mod style_rows;
mod surfaces;
mod taskbar;
mod top;
mod tray;
mod typed;
mod update_page;
mod updates;
mod widget;
mod worker;

use std::error::Error;
use std::ffi::OsString;
use std::sync::Arc;
use std::time::SystemTime;

use rune::prefs::Prefs;
use rune::{
    AnyWindowSpec, App, AppHandle, AppSpec, CpuFirst, RunOptions, WindowOptions, WindowSpec,
};
use sysbeat_core::{Click, GaugeRenderer, ScreenRect};
use sysbeat_plugins::{Plugin, check, usage};

use facts::Facts;
use monitor::{Listener, Monitor};
use placement::Spot;
use popup::{Page, Popup};
use profiles::Profiles;
use surfaces::Surfaces;
use taskbar::Taskbar;
use tray::{Actions, Indicator};
use updates::Updates;
use widget::Widget;

/// Also names the settings folder and the launch-at-login entry, so it must not change.
const APP_ID: &str = "com.phinbits.sysbeat";

fn main() {
    if let Some(code) = helper(std::env::args_os().skip(1)) {
        std::process::exit(code);
    }
    rune::set_app_id(APP_ID);
    // Launching at login makes a second copy likely.
    if !rune::is_headless() && !rune::single_instance(APP_ID) {
        return;
    }
    let options = RunOptions { accessory: true };
    rune::run_windows_with_cpu_first(options, CpuFirst::Only, move |_| {
        windows().unwrap_or_else(|error| {
            eprintln!("sysbeat: {error}");
            std::process::exit(1);
        })
    });
}

/// The modes that show nothing: how a bundled plugin's command measures, and how whoever writes a
/// plugin tries it. Returns the exit code, or `None` to start the app, which after an update first
/// waits for the old one to end.
fn helper(mut args: impl Iterator<Item = OsString>) -> Option<i32> {
    let mode = args.next()?;
    // Installed copies run this on a new version before they take it.
    if mode == sysbeat_update::PRINT_VERSION {
        println!("{}", sysbeat_update::VERSION);
        return Some(0);
    }
    if mode == usage::MODE {
        let args: Vec<String> = args.map(|a| a.to_string_lossy().into_owned()).collect();
        usage::run(&args);
        return Some(0);
    }
    if mode == check::MODE {
        let args: Vec<OsString> = args.collect();
        return Some(i32::from(!check::run(&args)));
    }
    if mode == sysbeat_update::UPDATED {
        let old = args.next().and_then(|id| id.to_str()?.parse().ok());
        old.into_iter().for_each(sysbeat_update::wait_for);
    }
    None
}

fn windows() -> Result<Vec<AnyWindowSpec>, Box<dyn Error>> {
    // Debug builds can snapshot the popup alone, or the gauges, with Rune's `--snap`.
    let headless = rune::is_headless();
    let prefs = if headless {
        Prefs::memory()
    } else {
        Prefs::open(APP_ID)
    };
    if let Some(folder) = catalog::plugin_folder(&prefs) {
        sysbeat_plugins::tidy(&folder);
    }
    let found = catalog::find(&prefs);
    let profiles = Profiles::load(prefs, &found.modules);
    let active = profiles.active(Facts::read(profiles.watch()));
    let monitor = Monitor::new(profiles.settings(active));
    let popup = popup_app(monitor.clone(), (profiles, found.plugins));
    let mut windows = Vec::new();
    if !headless {
        alerts::register(APP_ID);
        let taskbar = Taskbar::default();
        let actions = actions(&popup.handle());
        // Shared, as it holds a font of several megabytes.
        let renderer = Arc::new(GaugeRenderer::new()?);
        let widget = widget::app({
            let (renderer, actions) = (renderer.clone(), actions.clone());
            move |handle| Widget::new(handle, renderer, actions)
        });
        let (open, away) = (actions.open.clone(), monitor.clone());
        let heard = (move |click| open(click), move |on| away.set_away(on));
        taskbar.start(renderer.clone(), heard)?;
        let indicator = Indicator::new(renderer, monitor.gauges(), actions)?;
        let on_room = {
            let popup = popup.handle();
            move |no_room| popup.update(move |popup, _| popup.no_room = no_room)
        };
        let surfaces = Surfaces::new((indicator, taskbar), widget.handle(), on_room);
        start(monitor, popup.handle(), surfaces)?;
        windows.push(
            WindowSpec::from_app("widget", widget)
                .options(widget::window())
                .boxed(),
        );
    }
    let popup = WindowSpec::from_app("popup", popup).options(popup_window());
    windows.insert(0, popup.boxed());
    #[cfg(debug_assertions)]
    if headless {
        windows.push(WindowSpec::from_app("gauges", showcase::app()).boxed());
    }
    Ok(windows)
}

fn popup_app(monitor: Monitor, saved: (Profiles, Vec<Plugin>)) -> App<Popup> {
    let size = (popup::WIDTH, 480.0);
    let spec = AppSpec::<Popup> {
        // Rune's default minimum is wider than the popup.
        min_size: Some((popup::WIDTH, 1.0)),
        // The system's own, as in its menus.
        families: ("system-ui", "ui-monospace"),
        scenes: &scenes::ALL,
        on_key: Some(popup::on_key),
        ..AppSpec::without_init("Sysbeat", size, popup::view)
    };
    let app = App::new(spec);
    let handle = app.handle();
    app.init(move || {
        let mut popup = Popup::new(monitor, saved, handle.clone());
        let updates = (!rune::is_headless()).then(|| Updates::built_in(handle));
        if let Some(updates) = updates.flatten() {
            popup.use_updates(updates);
        }
        popup
    })
    .windowless()
    .fit_content_height()
    // A small popup redrawn every few seconds: the GPU renderer tripled its memory on macOS.
    .cpu_first(CpuFirst::Only)
    .on_focus(popup::on_focus)
    .on_reopen(popup::on_reopen)
    .on_quit(|popup, _| popup.before_quit())
}

fn popup_window() -> WindowOptions {
    WindowOptions::default()
        .visible(false)
        .borderless(true)
        .transparent(popup::ROUNDED)
        .resizable(false)
        .always_on_top(true)
        .macos(|m| m.nonactivating_panel(true))
        .windows(|w| w.tool_window(true))
        .linux(|l| l.skip_taskbar(true))
}

/// What the menu bar item, the taskbar strip and the widget do.
fn actions(popup: &AppHandle<Popup>) -> Actions {
    Actions {
        open: Arc::new(toggler(popup)),
        moved: Arc::new({
            let popup = popup.clone();
            move |position| {
                popup.update(move |popup, _| popup.place_widget(position));
            }
        }),
    }
}

/// Starts sampling, and shows every reading.
fn start(
    monitor: Monitor,
    popup: AppHandle<Popup>,
    surfaces: Surfaces,
) -> Result<(), Box<dyn Error>> {
    popup.update({
        let (window, indicator) = (popup.clone(), surfaces.indicator.clone());
        let (monitor, taskbar) = (monitor.clone(), surfaces.taskbar.clone());
        let strip = taskbar.clone();
        move |popup, _| {
            // This runs on the event loop, so all has started: only now may an update's old app go.
            if sysbeat_update::certificate().is_some() {
                std::thread::spawn(sysbeat_update::tidy);
            }
            popup.on_reopen(move || {
                let anchor = indicator.rect().or_else(|| strip.rect());
                open_popup(&window, Page::Overview, anchor);
            });
            popup.on_quit(move || {
                monitor.stop();
                taskbar.stop();
            });
        }
    });
    monitor.start(Listener {
        on_gauges: Box::new(move |gauges, settings| surfaces.show(gauges, settings)),
        read_facts: Box::new(Facts::read),
        on_facts: Box::new({
            let popup = popup.clone();
            move |facts| popup.update(move |popup, _| popup.learn(facts))
        }),
        on_view: Box::new(move || popup.update_if(|popup, _| popup.refresh())),
        on_alert: Box::new(alerts::post),
    })
}

/// Opens the clicked module's page, or closes the popup if that page is open.
fn toggler(popup: &AppHandle<Popup>) -> impl Fn(Click) + Send + Sync + 'static {
    let popup = popup.clone();
    move |click| {
        let window = popup.clone();
        popup.update(move |state, _| {
            let page = state.page_of(click.module);
            // Depending on the platform, clicking the icon may or may not take the popup's focus.
            let visible = window.is_visible();
            if state.page() != page || !visible && !state.just_closed() {
                open_popup(&window, page, Some(click.anchor));
            } else if visible {
                state.closed();
                window.close();
            }
        });
    }
}

/// Without an anchor it opens in the corner where its icon would be.
fn open_popup(popup: &AppHandle<Popup>, page: Page, anchor: Option<ScreenRect>) {
    let window = popup.clone();
    popup.update(move |state, tx| {
        state.show(page);
        state.look_if_due(SystemTime::now());
        let size = (popup::WIDTH, state.height());
        let beside = anchor.and_then(|a| Spot::beside(a, size));
        if let Some(spot) = beside.or_else(|| Spot::in_corner(size)) {
            placement::place((&window, tx), &spot, size);
        }
        if !window.is_visible() {
            window.open();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_ends_without_starting_the_app() {
        let run = |args: &[&str]| helper(args.iter().map(OsString::from));
        assert_eq!(run(&["check", "/no/such/folder"]), Some(1));
        assert_eq!(run(&["check"]), Some(1));
        assert_eq!(run(&["version"]), Some(0));
        assert_eq!(run(&["--snap", "popup.png"]), None);
        assert_eq!(run(&[]), None);
    }
}
