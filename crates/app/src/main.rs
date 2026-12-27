#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod alerts;
mod bars_page;
mod catalog;
mod chart;
mod controls;
mod facts;
mod icons;
mod login;
mod monitor;
mod options_page;
mod panel;
mod placement;
mod popup;
mod profiles;
mod profiles_page;
mod reorder;
mod saved;
mod scenes;
mod settings;
mod settings_page;
mod stats;
mod surfaces;
mod taskbar;
mod top;
mod tray;
mod widget;
mod worker;

use std::error::Error;
use std::sync::Arc;

use rune::prefs::Prefs;
use rune::{
    AnyWindowSpec, App, AppHandle, AppSpec, CpuFirst, ResizeAnchor, RunOptions, WindowOptions,
    WindowSpec,
};
use sysbeat_core::{Click, GaugeRenderer, ScreenRect};

use facts::Facts;
use monitor::{Listener, Monitor};
use popup::{Page, Popup};
use profiles::Profiles;
use surfaces::Surfaces;
use taskbar::Taskbar;
use tray::{Actions, Indicator};
use widget::Widget;

/// Also names the settings folder and the launch-at-login entry, so it must not change.
const APP_ID: &str = "dev.sysbeat.app";

fn main() {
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

fn windows() -> Result<Vec<AnyWindowSpec>, Box<dyn Error>> {
    // Debug builds can snapshot the popup alone, with Rune's `--snap`.
    let headless = rune::is_headless();
    let prefs = if headless {
        Prefs::memory()
    } else {
        Prefs::open(APP_ID)
    };
    let modules = catalog::find(&prefs).modules;
    let profiles = Profiles::load(prefs, &modules);
    let active = profiles.active(Facts::read(profiles.watch()));
    let monitor = Monitor::new(profiles.settings(active));
    let popup = popup_app(monitor.clone(), profiles);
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
    Ok(windows)
}

fn popup_app(monitor: Monitor, profiles: Profiles) -> App<Popup> {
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
    app.init(move || Popup::new(monitor, profiles, handle))
        .windowless()
        .fit_content_height()
        // The edge nearest the icon stays put when the content grows.
        .resize_anchor(if cfg!(target_os = "macos") {
            ResizeAnchor::Top
        } else {
            ResizeAnchor::Bottom
        })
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
        move |popup, _| {
            popup.on_reopen(move || open_popup(&window, Page::Overview, indicator.rect()));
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
    popup.update(move |state, _| {
        state.show(page);
        let height = state.height();
        let beside = anchor.and_then(|a| popup_origin(a, height));
        let corner = || placement::corner((popup::WIDTH, height));
        if let Some((origin, scale)) = beside.or_else(corner) {
            placement::move_to(&window, origin, scale);
        }
        if !window.is_visible() {
            window.open();
        }
    });
}

fn popup_origin(anchor: ScreenRect, height: f32) -> Option<((i32, i32), f64)> {
    const GAP: f64 = 6.0;
    let display = placement::display_at(anchor)?;
    let (x, y) = display.position;
    let bounds = [x, y, display.size.0 as i32, display.size.1 as i32];
    let px = |points: f64| (points * display.scale).round() as i32;
    let size = [px(popup::WIDTH.into()), px(height.into())];
    let origin = placement::popup_origin(anchor, bounds, size, px(GAP));
    Some((origin, display.scale))
}
