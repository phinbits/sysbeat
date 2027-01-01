//! The floating widget: the gauges in a small window of their own, for when the menu bar or taskbar
//! has no room or isn't wanted.

use std::sync::Arc;

use rune::tok::{self, Theme, radius};
use rune::{
    App, AppHandle, AppSpec, CpuFirst, Cx, Drag, El, Phase, Pixels, PointerPress, Tx,
    WindowOptions, WindowPlacement, el, row,
};
use sysbeat_core::{Click, Gauge, GaugeRenderer, GaugeStyle, ScreenRect, strip_width};

use crate::placement;
use crate::popup::ROUNDED;
use crate::tray::{Actions, tooltip};

pub const HEIGHT: f32 = 30.0;
pub const PADDING: f32 = 7.0;
/// A press that moves less than this is a click.
const SLOP: f32 = 4.0;

/// Tells where the pointer is in desktop pixels, given the pixels per point.
type Pointer = Box<dyn Fn(f64) -> Option<(i32, i32)>>;

/// A press under way.
#[derive(Clone, Copy)]
struct Grab {
    /// The spot that was pressed, in pixels from the widget's top left.
    spot: (i32, i32),
    moved: bool,
}

pub struct Widget {
    handle: AppHandle<Widget>,
    gauges: Vec<Gauge>,
    renderer: Arc<GaugeRenderer>,
    pixels: Pixels,
    actions: Actions,
    /// Top left, in desktop pixels.
    position: (i32, i32),
    /// Pixels per point.
    scale: f64,
    pointer: Pointer,
    grabbed: Option<Grab>,
}

impl Widget {
    pub fn new(handle: AppHandle<Widget>, renderer: Arc<GaugeRenderer>, actions: Actions) -> Self {
        Self {
            handle,
            gauges: Vec::new(),
            renderer,
            pixels: Pixels::new(),
            actions,
            position: (0, 0),
            scale: 1.0,
            pointer: Box::new(sysbeat_taskbar::pointer),
            grabbed: None,
        }
    }

    /// Its part of the screen.
    fn bounds(&self) -> ScreenRect {
        let (x, y) = self.position;
        let (width, height) = size(&self.gauges);
        let px = |points: f32| (f64::from(points) * self.scale).round() as i32;
        [x, y, px(width), px(height)]
    }
}

pub fn app(init: impl FnOnce(AppHandle<Widget>) -> Widget + 'static) -> App<Widget> {
    let spec = AppSpec::<Widget> {
        min_size: Some((1.0, 1.0)),
        ..AppSpec::without_init("Sysbeat gauges", (1.0, HEIGHT), view)
    };
    let app = App::new(spec);
    let handle = app.handle();
    app.init(move || init(handle))
        .windowless()
        .cpu_first(CpuFirst::Only)
        .on_placement(on_placement)
}

pub fn window() -> WindowOptions {
    // On every desktop, but like the menu bar not over a full-screen app (NSWindow.h).
    const CAN_JOIN_ALL_SPACES: usize = 1 << 0;
    const STATIONARY: usize = 1 << 4;
    const IGNORES_CYCLE: usize = 1 << 6;
    WindowOptions::default()
        .visible(false)
        .borderless(true)
        .transparent(ROUNDED)
        .resizable(false)
        .always_on_top(true)
        .macos(|m| {
            m.nonactivating_panel(true)
                .collection_behavior(CAN_JOIN_ALL_SPACES | STATIONARY | IGNORES_CYCLE)
        })
        .windows(|w| w.tool_window(true))
        .linux(|l| l.skip_taskbar(true))
}

/// Shows the gauges, at `saved` if that is still on a display.
pub fn show(widget: &AppHandle<Widget>, gauges: Vec<Gauge>, saved: Option<(i32, i32)>) {
    let window = widget.clone();
    widget.update(move |widget, tx| {
        let resized = strip_width(&widget.gauges) != strip_width(&gauges);
        widget.gauges = gauges;
        let size = size(&widget.gauges);
        if resized {
            tx.resize_window_instant(size);
        }
        let visible = window.is_visible();
        // Wider, it might not fit where it is.
        if (!visible || resized && widget.grabbed.is_none())
            && let Some((position, scale)) = placement::widget_origin(saved, size)
        {
            (widget.position, widget.scale) = (position, scale);
            placement::move_to(&window, position, scale);
        }
        if !visible {
            window.show();
        }
    });
}

fn size(gauges: &[Gauge]) -> (f32, f32) {
    (strip_width(gauges) + 2.0 * PADDING, HEIGHT)
}

/// The system moves it too, such as when its display is unplugged.
fn on_placement(widget: &mut Widget, placement: WindowPlacement, _: &mut Tx) -> bool {
    if widget.grabbed.is_none() {
        widget.position = placement.position;
    }
    widget.scale = placement.scale;
    false
}

fn view(widget: &Widget, cx: &mut Cx<Widget>) -> El {
    let dark = cx.system_dark();
    let theme = tok::theme(dark);
    let strip = Strip {
        renderer: &widget.renderer,
        scale: cx.env().scale,
        dark,
    };
    card(theme)
        .key("gauges")
        .role("button")
        .label(tooltip(&widget.gauges))
        .w_full()
        .h_full()
        .on_drag(drag)
        .on_secondary_press(overview)
        .child(strip.draw(&widget.gauges, &widget.pixels, HEIGHT))
}

/// Draws gauges as an image, in the ink for a dark or a light background.
pub struct Strip<'a> {
    pub renderer: &'a GaugeRenderer,
    pub scale: f32,
    pub dark: bool,
}

impl Strip<'_> {
    pub fn draw(&self, gauges: &[Gauge], pixels: &Pixels, height: f32) -> El {
        let style = GaugeStyle {
            height: (height * self.scale).round() as u32,
            scale: self.scale,
            ink: if self.dark { [255; 3] } else { [0; 3] },
        };
        let image = self.renderer.strip(gauges, style);
        let width = image.width as f32 / self.scale;
        pixels.set(image.width, image.height, image.rgba);
        el().size(width, height).pixels(pixels)
    }
}

/// What the gauges are on.
pub fn card(theme: Theme) -> El {
    row()
        .center()
        .radius(if ROUNDED { radius::LG } else { 0.0 })
        .fill(theme.card)
        .border(1.0, theme.card_border)
}

/// Moves the widget, or opens the gauge under a pointer that stayed put. `drag` counts from the
/// widget's own corner, which moves along, so it can't say how far to go.
fn drag(widget: &mut Widget, drag: &mut Drag, tx: &mut Tx) {
    // It moves the window and changes nothing in it.
    tx.live_only();
    let px = |points: f32| (f64::from(points) * widget.scale).round() as i32;
    let mut grab = match (drag.phase, widget.grabbed) {
        (Phase::Down, _) | (_, None) => Grab {
            spot: (px(drag.x), px(drag.y)),
            moved: false,
        },
        (_, Some(grab)) => grab,
    };
    grab.moved |= drag.dx.abs().max(drag.dy.abs()) >= SLOP;
    widget.grabbed = Some(grab);
    let pointer = (widget.pointer)(widget.scale).filter(|_| grab.moved);
    if let Some((x, y)) = pointer {
        widget.position = (x - grab.spot.0, y - grab.spot.1);
        placement::move_to(&widget.handle, widget.position, widget.scale);
    }
    if drag.phase != Phase::Up {
        return;
    }
    widget.grabbed = None;
    if grab.moved {
        (widget.actions.moved)(widget.position);
    } else if !drag.cancelled() {
        let bounds = widget.bounds();
        let x = bounds[0] + (f64::from(drag.x) * widget.scale) as i32;
        let gauges = (&*widget.gauges, widget.scale as f32);
        (widget.actions.open)(Click::at(x, bounds, gauges));
    }
}

fn overview(widget: &mut Widget, _: PointerPress, _: &mut Tx) {
    (widget.actions.open)(Click::on_all(widget.bounds()));
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::mpsc::{Receiver, channel};

    use rune::{Env, Runtime};
    use sysbeat_core::{Flags, History, Look, Module, Part, Reading, Style};

    use super::*;

    #[derive(Debug, PartialEq)]
    enum Done {
        Opened(Option<Module>, i32),
        Moved((i32, i32)),
    }

    /// The CPU and memory gauges at 100, 50, at two pixels per point.
    fn runtime(pointer: Pointer) -> (Runtime<Widget>, Receiver<Done>) {
        let (sender, done) = channel();
        let moved = sender.clone();
        let actions = Actions {
            open: Arc::new(move |click| {
                sender
                    .send(Done::Opened(click.module, click.anchor[1]))
                    .unwrap();
            }),
            moved: Arc::new(move |to| moved.send(Done::Moved(to)).unwrap()),
        };
        let handle = App::new(AppSpec::<Widget>::without_init("", (1.0, 1.0), view)).handle();
        let mut widget = Widget::new(handle, Arc::new(GaugeRenderer::new().unwrap()), actions);
        let style = Style {
            parts: [Part::Label, Part::Value].into_iter().collect(),
            ..Style::default()
        };
        let gauge = |m: Module| {
            let look = Look {
                style,
                toggles: Flags::default(),
                label: m.label.to_owned(),
            };
            Gauge::new(m, look, (&Reading::default(), &History::new(1)))
        };
        widget.gauges = [Module::CPU, Module::MEMORY].map(gauge).to_vec();
        (widget.position, widget.scale) = ((100, 50), 2.0);
        widget.pointer = pointer;
        let size = size(&widget.gauges);
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut runtime = Runtime::new(widget, view, size, env);
        runtime.frame(0.0);
        (runtime, done)
    }

    #[test]
    fn a_click_opens_the_gauge_under_it() {
        let (mut runtime, done) = runtime(Box::new(|_| None));
        for (x, module) in [(12.0, Module::CPU), (60.0, Module::MEMORY)] {
            runtime.pointer_down(x, 15.0);
            runtime.pointer_move(x + 1.0, 15.0);
            runtime.pointer_up(x + 1.0, 15.0);
            runtime.frame(1.0 / 60.0);
            assert_eq!(done.try_recv(), Ok(Done::Opened(Some(module), 50)));
        }
        assert!(done.try_recv().is_err());
    }

    #[test]
    fn a_drag_moves_it_and_opens_nothing() {
        let pointer = Rc::new(Cell::new((124, 80)));
        let at = pointer.clone();
        let (mut runtime, done) = runtime(Box::new(move |_| Some(at.get())));
        runtime.pointer_down(12.0, 15.0);
        runtime.frame(1.0 / 60.0);
        pointer.set((164, 60));
        runtime.pointer_move(32.0, 5.0);
        runtime.frame(2.0 / 60.0);
        // The widget has followed, so the pointer is over the same spot of it again.
        runtime.pointer_up(12.0, 15.0);
        runtime.frame(3.0 / 60.0);
        assert_eq!(done.try_recv(), Ok(Done::Moved((140, 30))));
        assert!(done.try_recv().is_err());
    }
}
