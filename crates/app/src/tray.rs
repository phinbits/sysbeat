use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use rune::{Tray, TrayError, TrayEvent, TrayIcon, TrayItem, TraySpec};
use sysbeat_core::{Gauge, GaugeRenderer};

use crate::placement::ScreenRect;

const SETTINGS: &str = "settings";
const QUIT: &str = "quit";

/// The menu bar item on macOS, the notification icon elsewhere.
pub struct Indicator {
    tray: Tray,
    renderer: GaugeRenderer,
    shown: Mutex<Vec<Gauge>>,
}

pub struct Actions {
    /// Gets the icon's screen rect.
    pub open: Box<dyn Fn(ScreenRect) + Send + Sync>,
    /// Gets it too, if the system has it: Windows hides icons that don't fit.
    pub settings: Box<dyn Fn(Option<ScreenRect>) + Send + Sync>,
    pub quit: Box<dyn Fn() + Send + Sync>,
}

impl Indicator {
    pub fn new(
        renderer: GaugeRenderer,
        gauges: Vec<Gauge>,
        actions: Actions,
    ) -> Result<Arc<Self>, TrayError> {
        let spec = TraySpec::new("dev.sysbeat.app", "Sysbeat", icon(&renderer, &gauges))
            .tooltip(tooltip(&gauges))
            .menu(vec![
                TrayItem::action(SETTINGS, "Settings…"),
                TrayItem::Separator,
                TrayItem::action(QUIT, "Quit Sysbeat"),
            ]);
        let slot: Arc<OnceLock<Arc<Self>>> = Arc::default();
        let from_event = slot.clone();
        let rect = move || from_event.get().and_then(|i| i.tray.rect());
        let tray = Tray::new(spec, move |event| match event {
            TrayEvent::Activate { .. } => {
                if let Some(rect) = rect() {
                    (actions.open)(rect);
                }
            }
            TrayEvent::Menu(id) if id == SETTINGS => (actions.settings)(rect()),
            TrayEvent::Menu(id) if id == QUIT => (actions.quit)(),
            _ => {}
        })?;
        let indicator = Arc::new(Self {
            tray,
            renderer,
            shown: Mutex::new(gauges),
        });
        Ok(slot.get_or_init(|| indicator).clone())
    }

    /// Redraws only when a displayed value changed. Callable from any thread.
    pub fn set(&self, gauges: &[Gauge]) -> Result<(), TrayError> {
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        if *shown == gauges {
            return Ok(());
        }
        self.tray.set_icon(icon(&self.renderer, gauges))?;
        self.tray.set_tooltip(tooltip(gauges));
        *shown = gauges.to_vec();
        Ok(())
    }
}

/// Labels, values and bars, tinted by macOS to suit the menu bar.
#[cfg(target_os = "macos")]
fn icon(renderer: &GaugeRenderer, gauges: &[Gauge]) -> TrayIcon {
    const POINTS: f32 = 22.0;
    let [one, two] = [1.0f32, 2.0].map(|scale| {
        let height = (POINTS * scale) as u32;
        renderer.strip(
            gauges,
            sysbeat_core::GaugeStyle {
                height,
                scale,
                ink: [0; 3],
            },
        )
    });
    let width = two.width as f32 / 2.0;
    TrayIcon::rgba(two.width, two.height, two.rgba)
        .with_rgba(one.width, one.height, one.rgba)
        .point_size(width, POINTS)
        .template(true)
}

/// Bars only: other trays give an icon a small square. The blue reads on light and dark.
#[cfg(not(target_os = "macos"))]
fn icon(renderer: &GaugeRenderer, gauges: &[Gauge]) -> TrayIcon {
    let image = renderer.icon(gauges, 32, [64, 140, 255]);
    TrayIcon::rgba(image.width, image.height, image.rgba)
}

fn tooltip(gauges: &[Gauge]) -> String {
    let parts: Vec<String> = gauges
        .iter()
        .map(|g| format!("{} {}", g.label, g.value_text()))
        .collect();
    parts.join("  ")
}
