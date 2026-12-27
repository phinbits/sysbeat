use std::time::{Duration, Instant};

use rune::prefs::Prefs;
use rune::tok::{self, Theme, radius, space, type_};
use rune::{AppHandle, Color, Cx, El, Key, KeyEvent, Tx, col, row, spacer, text};
use sysbeat_core::{History, Sample};

use crate::controls::button;
use crate::login::{self, Login};
use crate::monitor::Monitor;
use crate::settings::{HISTORY_WINDOW, Settings};
use crate::{settings_page, stats};

/// Rounded corners need a transparent window, and off macOS Rune draws those on the GPU only.
pub const ROUNDED: bool = cfg!(target_os = "macos");

pub const WIDTH: f32 = 288.0;
pub const CONTENT_WIDTH: f32 = WIDTH - 2.0 * space::S3;
const FOOTER: f32 = 24.0;

/// Clicking the tray icon while the popup is open first takes its focus, which closes it, and
/// only then reports the click. A click this soon after closing means "close", not "reopen".
const REOPEN_GUARD: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Stats,
    Settings,
}

pub struct Popup {
    pub history: History,
    pub settings: Settings,
    pub login: Login,
    pub save_error: Option<String>,
    pub handle: AppHandle<Popup>,
    page: Page,
    monitor: Monitor,
    prefs: Prefs,
    closed_at: Option<Instant>,
}

#[derive(Clone, Copy)]
pub struct Paint {
    pub theme: Theme,
    pub accent: Color,
}

impl Popup {
    pub fn new(monitor: Monitor, prefs: Prefs, handle: AppHandle<Popup>) -> Self {
        Self {
            history: monitor.history(),
            settings: monitor.settings(),
            login: Login::default(),
            save_error: None,
            handle,
            page: Page::Stats,
            monitor,
            prefs,
            closed_at: None,
        }
    }

    pub fn refresh(&mut self) {
        self.history = self.monitor.history();
    }

    pub fn show(&mut self, page: Page) {
        self.page = page;
        if page == Page::Settings {
            login::refresh(&mut self.login, &self.handle);
        }
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);
        self.monitor.apply(self.settings.clone());
        let saved = self.settings.save(&mut self.prefs);
        self.save_error = saved.err().map(|e| format!("Not saved: {e}"));
        // A new interval emptied the history. The latest sample still says what this machine has.
        if self.monitor.history().latest().is_some() {
            self.refresh();
        }
    }

    /// Replaces the history with fixed samples, for snapshots.
    pub fn fill(&mut self, samples: impl Iterator<Item = Sample>) {
        samples.for_each(|sample| self.history.push(sample));
    }

    pub fn just_closed(&self) -> bool {
        self.closed_at.is_some_and(|at| at.elapsed() < REOPEN_GUARD)
    }

    /// The laid-out height, needed to place the window before it opens.
    pub fn height(&self) -> f32 {
        let page = match self.page {
            Page::Stats => {
                let heights = stats::modules(&self.history).map(stats::height);
                let (sum, count) = heights.fold((0.0, 0), |(sum, n), h| (sum + h, n + 1));
                sum + space::S3 * (count - 1) as f32
            }
            Page::Settings => settings_page::height(self),
        };
        2.0 * space::S3 + page + space::S3 + FOOTER
    }
}

pub fn on_focus(popup: &mut Popup, focused: bool, tx: &mut Tx) {
    if !focused {
        close(popup, tx);
    }
}

pub fn on_key(popup: &mut Popup, event: &KeyEvent, tx: &mut Tx) -> bool {
    let escape = matches!(event.key, Key::Escape);
    if escape {
        close(popup, tx);
    }
    escape
}

fn close(popup: &mut Popup, tx: &mut Tx) {
    popup.closed_at = Some(Instant::now());
    tx.close_window();
}

pub fn view(popup: &Popup, cx: &mut Cx<Popup>) -> El {
    let dark = cx.system_dark();
    let theme = tok::theme(dark);
    let paint = Paint {
        theme,
        accent: tok::accent(0, dark),
    };
    let frame = col()
        .key("popup")
        .w_full()
        .px(space::S3)
        .py(space::S3)
        .gap(space::S3)
        .radius(if ROUNDED { radius::LG } else { 0.0 })
        .fill(theme.card)
        .border(1.0, theme.card_border);
    match popup.page {
        Page::Stats => stats::modules(&popup.history)
            .fold(frame, |frame, module| {
                frame.child(stats::section(module, &popup.history, paint))
            })
            .child(footer(
                span_caption(),
                button("Settings", paint, |popup| popup.show(Page::Settings)),
                theme,
            )),
        Page::Settings => frame.child(settings_page::view(popup, paint)).child(footer(
            String::new(),
            button("Done", paint, |popup| popup.show(Page::Stats)),
            theme,
        )),
    }
}

fn footer(caption: String, button: El, theme: Theme) -> El {
    row()
        .key("footer")
        .w_full()
        .h(FOOTER)
        .center_y()
        .child(text(caption).font(type_::BODY).color(theme.text_secondary))
        .child(spacer())
        .child(button)
}

fn span_caption() -> String {
    format!("Last {} minutes", HISTORY_WINDOW.as_secs() / 60)
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};
    use sysbeat_core::Module;

    use super::*;
    use crate::{popup_app, scenes};

    fn runtime(scene: &str) -> Runtime<Popup> {
        let monitor = Monitor::new(Settings::default());
        let handle = popup_app(monitor.clone(), Prefs::memory()).handle();
        let mut popup = Popup::new(monitor, Prefs::memory(), handle);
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

    #[test]
    fn the_window_is_placed_by_the_height_it_will_have() {
        for scene in ["busy", "no-battery", "settings"] {
            let runtime = runtime(scene);
            let footer = runtime.presented("footer").unwrap().0;
            let bottom = footer[1] + footer[3] + space::S3;
            assert_eq!(bottom, runtime.state.height(), "{scene}");
        }
    }

    #[test]
    fn switches_change_what_the_menu_bar_shows() {
        let mut runtime = runtime("settings");
        press(&mut runtime, "network");
        press(&mut runtime, "disk");
        let expected = [Module::Cpu, Module::Memory, Module::Disk];
        assert_eq!(runtime.state.monitor.settings().shown, expected);
        assert_eq!(Settings::load(&runtime.state.prefs).shown, expected);
    }

    #[test]
    fn the_last_module_cannot_be_switched_off() {
        let mut runtime = runtime("settings");
        for module in ["cpu", "memory", "network", "network"] {
            press(&mut runtime, module);
        }
        assert_eq!(runtime.state.settings.shown, [Module::Network]);
    }

    #[test]
    fn the_interval_and_pages_answer_to_presses() {
        let mut runtime = runtime("busy");
        press(&mut runtime, "Settings");
        press(&mut runtime, "5 s");
        assert_eq!(runtime.state.settings.interval, Duration::from_secs(5));
        press(&mut runtime, "Done");
        assert_eq!(runtime.state.page, Page::Stats);
    }
}
