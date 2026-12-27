use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use rune::{Tray, TrayError, TrayEvent, TrayIcon, TraySpec};
use sysbeat_core::{Click, Gauge, GaugeRenderer, ScreenRect};

/// The menu bar item on macOS, the notification icon elsewhere.
pub struct Indicator {
    tray: Tray,
    renderer: Arc<GaugeRenderer>,
    shown: Mutex<Shown>,
}

/// The gauges, and whether as a small icon only.
type Shown = (Vec<Gauge>, bool);

#[derive(Clone)]
pub struct Actions {
    pub open: Arc<dyn Fn(Click) + Send + Sync>,
    /// The floating widget was dragged there.
    pub moved: Arc<dyn Fn((i32, i32)) + Send + Sync>,
}

impl Indicator {
    pub fn new(
        renderer: Arc<GaugeRenderer>,
        gauges: Vec<Gauge>,
        actions: Actions,
    ) -> Result<Arc<Self>, TrayError> {
        let spec = TraySpec::new(crate::APP_ID, "Sysbeat", icon(&renderer, &gauges, true))
            .tooltip(tooltip(&gauges));
        let slot: Arc<OnceLock<Arc<Self>>> = Arc::default();
        let from_event = slot.clone();
        let rect = {
            let slot = slot.clone();
            move || slot.get().and_then(|i| i.tray.rect())
        };
        let tray = Tray::new(spec, move |event| match event {
            TrayEvent::Activate { .. } => {
                if let Some((indicator, rect)) = from_event.get().zip(rect()) {
                    let click = click(rect, &indicator.lock());
                    (actions.open)(click);
                }
            }
            // A right-click. Rune would show a menu next, but there is none.
            TrayEvent::MenuOpened => {
                if let Some(rect) = rect() {
                    (actions.open)(Click::on_all(rect));
                }
            }
            _ => {}
        })?;
        let indicator = Arc::new(Self {
            tray,
            renderer,
            shown: Mutex::new((gauges, true)),
        });
        Ok(slot.get_or_init(|| indicator).clone())
    }

    /// The icon's part of the screen, if the system has it.
    pub fn rect(&self) -> Option<ScreenRect> {
        self.tray.rect()
    }

    /// Redraws only when a displayed value changed. `small` leaves out what a floating widget
    /// shows already. Callable from any thread.
    pub fn set(&self, gauges: &[Gauge], small: bool) -> Result<(), TrayError> {
        let mut shown = self.lock();
        if shown.0 == gauges && shown.1 == small {
            return Ok(());
        }
        self.tray.set_icon(icon(&self.renderer, gauges, small))?;
        self.tray.set_tooltip(tooltip(gauges));
        *shown = (gauges.to_vec(), small);
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Rune doesn't tell where in the item the click was, but the pointer is still there. It isn't
/// when the item was pressed by keyboard or VoiceOver, which means all of it.
#[cfg(target_os = "macos")]
fn click(rect: ScreenRect, (gauges, small): &Shown) -> Click {
    let scale = crate::placement::display_at(rect).map_or(1.0, |d| d.scale);
    let x = (rune_objc::app_kit::NSEvent::mouse_location().x * scale).round() as i32;
    if !small && (rect[0]..rect[0] + rect[2]).contains(&x) {
        Click::at(x, rect, (gauges, scale as f32))
    } else {
        Click::on_all(rect)
    }
}

/// The bars are too small to aim at.
#[cfg(not(target_os = "macos"))]
fn click(rect: ScreenRect, _shown: &Shown) -> Click {
    Click::on_all(rect)
}

/// Labels, values and bars, or when `small` just bars, tinted by macOS to suit the menu bar.
#[cfg(target_os = "macos")]
fn icon(renderer: &GaugeRenderer, gauges: &[Gauge], small: bool) -> TrayIcon {
    const POINTS: f32 = 22.0;
    const SMALL: f32 = 16.0;
    if small {
        let [one, two] = [1.0, 2.0].map(|scale| {
            let size = (SMALL * scale) as u32;
            renderer.icon(gauges, size, [0; 3])
        });
        return template([one, two], (SMALL, SMALL));
    }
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
    template([one, two], (width, POINTS))
}

/// An image at one and two pixels per point.
#[cfg(target_os = "macos")]
fn template([one, two]: [sysbeat_core::Image; 2], (width, height): (f32, f32)) -> TrayIcon {
    TrayIcon::rgba(two.width, two.height, two.rgba)
        .with_rgba(one.width, one.height, one.rgba)
        .point_size(width, height)
        .template(true)
}

/// Bars only: other trays give an icon a small square. The blue reads on light and dark.
#[cfg(not(target_os = "macos"))]
fn icon(renderer: &GaugeRenderer, gauges: &[Gauge], _small: bool) -> TrayIcon {
    let image = renderer.icon(gauges, 32, [64, 140, 255]);
    TrayIcon::rgba(image.width, image.height, image.rgba)
}

pub fn tooltip(gauges: &[Gauge]) -> String {
    let parts: Vec<String> = gauges.iter().map(Gauge::describe).collect();
    parts.join("  ")
}
