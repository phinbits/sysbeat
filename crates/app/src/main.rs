#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod chart;
mod controls;
mod login;
mod monitor;
mod placement;
mod popup;
mod scenes;
mod settings;
mod settings_page;
mod stats;
mod taskbar;
mod tray;

use std::error::Error;

use rune::prefs::Prefs;
use rune::{
    App, AppHandle, AppSpec, CpuFirst, ResizeAnchor, RunOptions, WindowOptions, WindowSpec,
};
use sysbeat_core::GaugeRenderer;

use monitor::Monitor;
use placement::ScreenRect;
use popup::{Page, Popup};
use settings::Settings;
use taskbar::Taskbar;
use tray::{Actions, Indicator};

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
        // Debug builds can snapshot the popup alone, with Rune's `--snap`.
        let headless = rune::is_headless();
        let prefs = if headless {
            Prefs::memory()
        } else {
            Prefs::open(APP_ID)
        };
        let monitor = Monitor::new(Settings::load(&prefs));
        let app = popup_app(monitor.clone(), prefs);
        if !headless && let Err(error) = start(monitor, app.handle()) {
            eprintln!("sysbeat: {error}");
            std::process::exit(1);
        }
        [WindowSpec::from_app("popup", app).options(popup_window())]
    });
}

fn popup_app(monitor: Monitor, prefs: Prefs) -> App<Popup> {
    let size = (popup::WIDTH, 480.0);
    let spec = AppSpec::<Popup> {
        scenes: &scenes::ALL,
        on_key: Some(popup::on_key),
        ..AppSpec::without_init("Sysbeat", size, popup::view)
    };
    let app = App::new(spec);
    let handle = app.handle();
    app.init(move || Popup::new(monitor, prefs, handle))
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

/// Puts the gauges in the menu bar or taskbar and starts sampling.
fn start(monitor: Monitor, popup: AppHandle<Popup>) -> Result<(), Box<dyn Error>> {
    let taskbar = Taskbar::default();
    let actions = Actions {
        open: Box::new(toggler(&popup)),
        settings: Box::new({
            let popup = popup.clone();
            move |anchor| open_popup(&popup, Page::Settings, anchor)
        }),
        quit: Box::new({
            let (popup, taskbar) = (popup.clone(), taskbar.clone());
            move || {
                taskbar.stop();
                popup.quit();
            }
        }),
    };
    let indicator = Indicator::new(GaugeRenderer::new()?, monitor.gauges(), actions)?;
    taskbar.start(toggler(&popup))?;
    monitor.start(move |gauges| {
        if let Err(error) = indicator.set(&gauges) {
            eprintln!("sysbeat: tray icon: {error}");
        }
        taskbar.set(gauges);
        if popup.is_visible() {
            popup.update(|popup, _| popup.refresh());
        }
    })
}

/// Opens the charts, or closes the popup if it's open.
fn toggler(popup: &AppHandle<Popup>) -> impl Fn(ScreenRect) + Send + Sync + 'static {
    let popup = popup.clone();
    move |anchor| {
        let window = popup.clone();
        popup.update(move |state, _| {
            // Depending on the platform, clicking the icon may or may not take the popup's focus.
            if window.is_visible() {
                window.close();
            } else if !state.just_closed() {
                open_popup(&window, Page::Stats, Some(anchor));
            }
        });
    }
}

/// Without an anchor the system places a new window.
fn open_popup(popup: &AppHandle<Popup>, page: Page, anchor: Option<ScreenRect>) {
    let window = popup.clone();
    popup.update(move |state, _| {
        state.refresh();
        state.show(page);
        if window.is_visible() {
            return;
        }
        if let Some(origin) = anchor.and_then(|a| popup_origin(a, state.height())) {
            window.set_position(origin);
        }
        window.open();
    });
}

fn popup_origin(anchor: ScreenRect, height: f32) -> Option<(i32, i32)> {
    const GAP: f64 = 6.0;
    rune::displays().into_iter().find_map(|display| {
        let (x, y) = display.position;
        let (width, full_height) = display.size;
        let bounds = [x, y, width as i32, full_height as i32];
        let px = |points: f64| (points * display.scale).round() as i32;
        let size = [px(popup::WIDTH.into()), px(height.into())];
        placement::contains(bounds, anchor)
            .then(|| placement::popup_origin(anchor, bounds, size, px(GAP)))
    })
}
