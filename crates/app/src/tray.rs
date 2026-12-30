#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use rune::{Tray, TrayError, TrayEvent, TrayIcon, TraySpec};
#[cfg(target_os = "macos")]
use sysbeat_core::GaugeStyle;
use sysbeat_core::{Click, Gauge, GaugeRenderer, ScreenRect};

/// The menu bar item on macOS, the notification icon elsewhere.
pub struct Indicator {
    /// `None` while hidden.
    tray: Mutex<Option<Tray>>,
    renderer: Arc<GaugeRenderer>,
    actions: Actions,
    shown: Mutex<Shown>,
    /// Whether the menu bar is dark, which only colored gauges need to know.
    #[cfg(target_os = "macos")]
    dark: AtomicBool,
    /// For what the tray calls.
    me: Weak<Self>,
}

type Shown = (Vec<Gauge>, Form);

/// What the indicator looks like. Off macOS it is the app's icon whenever it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Gauges,
    /// Leaves out what a floating widget shows already.
    Small,
    /// While the Windows taskbar has the strip, which opens the same pages.
    Hidden,
}

#[derive(Clone)]
pub struct Actions {
    pub open: Arc<dyn Fn(Click) + Send + Sync>,
    /// The floating widget was dragged there.
    pub moved: Arc<dyn Fn((i32, i32)) + Send + Sync>,
}

impl Indicator {
    /// It shows from the start, as there may be nothing else to click.
    pub fn new(
        renderer: Arc<GaugeRenderer>,
        gauges: Vec<Gauge>,
        actions: Actions,
    ) -> Result<Arc<Self>, TrayError> {
        // macOS lets only the main thread make it, and that is here.
        let form = Form::Small;
        let indicator = Arc::new_cyclic(|me| Self {
            tray: Mutex::default(),
            renderer,
            actions,
            shown: Mutex::new((gauges.clone(), form)),
            #[cfg(target_os = "macos")]
            dark: AtomicBool::new(true),
            me: me.clone(),
        });
        indicator.update(&gauges, form)?;
        Ok(indicator)
    }

    /// The icon's part of the screen, if it shows and the system has it.
    pub fn rect(&self) -> Option<ScreenRect> {
        lock(&self.tray).as_ref()?.rect()
    }

    /// Redraws only when a displayed value changed. Callable from any thread.
    pub fn set(&self, gauges: &[Gauge], form: Form) -> Result<(), TrayError> {
        let mut shown = lock(&self.shown);
        if shown.0 == gauges && shown.1 == form {
            return Ok(());
        }
        self.update(gauges, form)?;
        *shown = (gauges.to_vec(), form);
        Ok(())
    }

    /// Redraws colored gauges when the menu bar turned light or dark, which macOS only tells the
    /// main thread.
    #[cfg(target_os = "macos")]
    pub fn follow_appearance(&self) {
        let Some(dark) = sysbeat_taskbar::menu_bar_dark() else {
            return;
        };
        if self.dark.swap(dark, Ordering::Relaxed) == dark {
            return;
        }
        let shown = lock(&self.shown);
        if let Err(error) = self.update(&shown.0, shown.1) {
            eprintln!("sysbeat: tray icon: {error}");
        }
    }

    fn update(&self, gauges: &[Gauge], form: Form) -> Result<(), TrayError> {
        if form == Form::Hidden {
            // Dropped without the lock: that waits for the tray's thread, which may want it.
            let tray = lock(&self.tray).take();
            drop(tray);
            return Ok(());
        }
        let mut tray = lock(&self.tray);
        let Some(tray) = &*tray else {
            *tray = Some(self.make(gauges, form)?);
            return Ok(());
        };
        #[cfg(target_os = "macos")]
        tray.set_icon(icon(&self.renderer, (gauges, form), self.dark_bar())?)?;
        tray.set_tooltip(tooltip(gauges));
        Ok(())
    }

    fn make(&self, gauges: &[Gauge], form: Form) -> Result<Tray, TrayError> {
        let icon = icon(&self.renderer, (gauges, form), self.dark_bar())?;
        let spec = TraySpec::new(crate::APP_ID, "Sysbeat", icon).tooltip(tooltip(gauges));
        let me = self.me.clone();
        Tray::new(spec, move |event| {
            if let Some(indicator) = me.upgrade() {
                indicator.hear(&event);
            }
        })
    }

    #[cfg(target_os = "macos")]
    fn dark_bar(&self) -> bool {
        self.dark.load(Ordering::Relaxed)
    }

    /// Only the menu bar item is inked to suit its bar.
    #[cfg(not(target_os = "macos"))]
    fn dark_bar(&self) -> bool {
        false
    }

    fn hear(&self, event: &TrayEvent) {
        let click = match event {
            TrayEvent::Activate { .. } => Self::click,
            // A right-click. Rune would show a menu next, but there is none.
            TrayEvent::MenuOpened => |_: &Self, rect| Click::on_all(rect),
            _ => return,
        };
        if let Some(rect) = self.rect() {
            (self.actions.open)(click(self, rect));
        }
    }

    /// Rune doesn't tell where in the item the click was, but the pointer is still there. It isn't
    /// when the item was pressed by keyboard or VoiceOver, which means all of it.
    #[cfg(target_os = "macos")]
    fn click(&self, rect: ScreenRect) -> Click {
        let (gauges, form) = &*lock(&self.shown);
        let scale = crate::placement::display_at(rect).map_or(1.0, |d| d.scale);
        let x = (rune_objc::app_kit::NSEvent::mouse_location().x * scale).round() as i32;
        if *form == Form::Gauges && (rect[0]..rect[0] + rect[2]).contains(&x) {
            Click::at(x, rect, (gauges, scale as f32))
        } else {
            Click::on_all(rect)
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn click(&self, rect: ScreenRect) -> Click {
        Click::on_all(rect)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Labels, values and bars, or when small just bars. Without colors it is a template, which macOS
/// tints to suit the menu bar. With one, the plain parts are inked here for a dark or light bar.
#[cfg(target_os = "macos")]
fn icon(
    renderer: &GaugeRenderer,
    (gauges, form): (&[Gauge], Form),
    dark: bool,
) -> Result<TrayIcon, TrayError> {
    const POINTS: f32 = 22.0;
    const SMALL: f32 = 16.0;
    if form == Form::Small {
        let images = [1.0, 2.0].map(|scale| {
            let size = (SMALL * scale) as u32;
            renderer.icon(gauges, size, [0; 3])
        });
        return Ok(image(images, (SMALL, SMALL)));
    }
    let colored = gauges.iter().any(Gauge::is_colored);
    let ink = if colored && dark { [255; 3] } else { [0; 3] };
    let [one, two] = [1.0f32, 2.0].map(|scale| {
        let height = (POINTS * scale) as u32;
        renderer.strip(gauges, GaugeStyle { height, scale, ink })
    });
    let width = two.width as f32 / 2.0;
    Ok(image([one, two], (width, POINTS)).template(!colored))
}

/// A template image at one and two pixels per point.
#[cfg(target_os = "macos")]
fn image([one, two]: [sysbeat_core::Image; 2], (width, height): (f32, f32)) -> TrayIcon {
    TrayIcon::rgba(two.width, two.height, two.rgba)
        .with_rgba(one.width, one.height, one.rgba)
        .point_size(width, height)
        .template(true)
}

/// The app's icon in each size of its file, from which the system picks.
#[cfg(not(target_os = "macos"))]
fn icon(_: &GaugeRenderer, _: (&[Gauge], Form), _: bool) -> Result<TrayIcon, TrayError> {
    tray_images()
        .map(|(_, png)| TrayIcon::from_png(png))
        .reduce(|all, image| Ok(all?.with_representation(image?)))
        .expect("the file has images")
}

/// The widths and PNGs of the app's icon that a tray may need.
#[cfg(not(target_os = "macos"))]
fn tray_images() -> impl Iterator<Item = (u8, &'static [u8])> {
    let images = crate::ico::images(include_bytes!("../icon/sysbeat.ico"));
    // A width of 0 means 256, which no tray needs.
    let images = images.map(|(entry, png)| (entry[0], png));
    images.filter(|(width, _)| *width != 0)
}

pub fn tooltip(gauges: &[Gauge]) -> String {
    let parts: Vec<String> = gauges.iter().map(Gauge::describe).collect();
    parts.join("  ")
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn the_logo_has_an_image_for_every_tray_size() {
        let widths: Vec<u8> = tray_images().map(|(width, _)| width).collect();
        assert_eq!(widths, [16, 20, 24, 32, 40, 48, 64]);
        assert!(tray_images().all(|(_, png)| TrayIcon::from_png(png).is_ok()));
    }
}
