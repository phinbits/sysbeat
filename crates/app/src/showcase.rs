//! The README's picture of the gauges: `--snap docs/images/gauges.png --window gauges --scale 3`.
//!
//! Settings and readings are made up. The gauges and their drawing are the app's own.

use rune::tok::{self, radius, type_};
use rune::{App, AppSpec, Color, Cx, El, Pixels, col, row, spacer, text};
use sysbeat_core::{
    ARROWS, Coloring, Gauge, GaugeRenderer, Levels, Module, Part, Preset, Reading, Swatch,
};

use crate::faces::Target;
use crate::monitor::{Data, Monitor};
use crate::settings::Settings;
use crate::widget::{self, Strip};

const WIDTH: f32 = 560.0;
/// All the rows and the space around them. A snapshot doesn't fit the window to them.
const HEIGHT: f32 = 464.0;
const NAME_WIDTH: f32 = 130.0;
const STRIP_HEIGHT: f32 = 28.0;
/// The Windows taskbar at 100%.
const TASKBAR_HEIGHT: f32 = 48.0;

const MODULES: [Module; 4] = [
    Module::CPU,
    Module::MEMORY,
    Module::NETWORK,
    Module::BATTERY,
];
/// The last readings of CPU, memory and battery, in percent.
const CALM: [f32; 3] = [37.0, 62.0, 76.0];
const BUSY: [f32; 3] = [94.0, 83.0, 18.0];

pub struct Showcase {
    renderer: GaugeRenderer,
    looks: Vec<Sample>,
    styles: Vec<Sample>,
    /// In the menu bar, on the taskbar and floating.
    places: [Sample; 3],
}

struct Sample {
    name: &'static str,
    gauges: Vec<Gauge>,
    pixels: Pixels,
}

pub fn app() -> App<Showcase> {
    let spec = AppSpec::<Showcase> {
        min_size: Some((1.0, 1.0)),
        families: ("system-ui", "ui-monospace"),
        ..AppSpec::without_init("Sysbeat gauges", (WIDTH, HEIGHT), view)
    };
    App::new(spec).init(init).windowless()
}

fn init() -> Showcase {
    let looks = Preset::ALL.map(|preset| {
        sample(preset.name(), CALM, |settings| {
            settings.restyle(Target::Default, |style| preset.apply(style));
        })
    });
    let styles = [
        sample("Colors by level", BUSY, |settings| {
            settings.restyle(Target::Default, |style| {
                style.color = Coloring::Levels(Levels::preset(false));
            });
        }),
        sample("With charts", CALM, |settings| {
            settings.restyle(Target::Default, |style| {
                style.parts.set(Part::Bar, false);
                style.parts.set(Part::Chart, true);
            });
        }),
        sample("Own colors and pies", CALM, own_colors),
    ];
    Showcase {
        renderer: GaugeRenderer::new().expect("a system font"),
        looks: looks.into(),
        styles: styles.into(),
        places: ["macOS menu bar", "Windows taskbar", "Floating"]
            .map(|name| sample(name, CALM, |_| {})),
    }
}

fn own_colors(settings: &mut Settings) {
    settings.restyle(Target::Default, |style| {
        style.parts.set(Part::Bar, false);
        style.parts.set(Part::Pie, true);
    });
    let colors = [Swatch::Blue, Swatch::Purple, Swatch::Teal, Swatch::Green];
    for (module, swatch) in MODULES.into_iter().zip(colors) {
        settings.restyle(Target::Gauge(module, 0), |style| {
            style.color = Coloring::One(sysbeat_core::Color::Named(swatch));
        });
    }
}

/// The gauges the app would show with these settings and readings.
fn sample(name: &'static str, levels: [f32; 3], change: impl FnOnce(&mut Settings)) -> Sample {
    let mut settings = Settings::new(&MODULES);
    for choice in &mut settings.modules {
        choice.enabled = true;
    }
    // Off until the user turns them on, but they tell which gauge is the network's.
    settings.set(Module::NETWORK, |choice| choice.toggles.set(ARROWS, true));
    change(&mut settings);
    let length = settings.history_len();
    let monitor = Monitor::new(settings);
    let [cpu, memory, battery] = levels;
    let network = [2.4 * 1024.0 * 1024.0, 310.0 * 1024.0].map(Some);
    for (module, percent) in MODULES.into_iter().zip([cpu, memory, 0.0, battery]) {
        let mut data = Data::new(length);
        // A chart that ends at the reading.
        for share in [
            0.3, 0.4, 0.35, 0.6, 0.5, 0.8, 0.7, 0.45, 0.55, 0.9, 0.65, 0.75, 0.85, 1.0,
        ] {
            data.reading = if module == Module::NETWORK {
                Reading {
                    levels: network.map(|rate| rate.map(|rate| rate * share)),
                    ..Reading::default()
                }
            } else {
                Reading::percent(Some(percent * share))
            };
            data.history.push(&data.reading);
        }
        monitor.lock().data.insert(module, data);
    }
    Sample {
        name,
        gauges: monitor.gauges(),
        pixels: Pixels::new(),
    }
}

fn view(showcase: &Showcase, cx: &mut Cx<Showcase>) -> El {
    let paint = Paint {
        renderer: &showcase.renderer,
        dark: cx.system_dark(),
        scale: cx.env().scale,
    };
    let theme = tok::theme(paint.dark);
    col()
        .w_full()
        .h_full()
        .padding(16.0)
        .gap(14.0)
        .fill(theme.card)
        .child(paint.section("Looks", &showcase.looks))
        .child(paint.section("More styles", &showcase.styles))
        .child(paint.places(&showcase.places))
}

#[derive(Clone, Copy)]
struct Paint<'a> {
    renderer: &'a GaugeRenderer,
    dark: bool,
    scale: f32,
}

impl Paint<'_> {
    /// The gauges as an image `height` points tall, in the ink for a dark or a light bar.
    fn image(self, sample: &Sample, height: f32, dark: bool) -> El {
        let strip = Strip {
            renderer: self.renderer,
            scale: self.scale,
            dark,
        };
        strip.draw(&sample.gauges, &sample.pixels, height)
    }

    /// A line with what it shows named at the left.
    fn line(self, name: &str, shown: El) -> El {
        let name = text(name.to_owned())
            .font(type_::LABEL)
            .color(tok::theme(self.dark).text);
        let name = row().w(NAME_WIDTH).child(name);
        row().w_full().center_y().child(name).child(shown)
    }

    fn block(self, title: &str) -> El {
        let title = text(title.to_owned())
            .font(type_::SECTION)
            .color(tok::theme(self.dark).text_secondary);
        col().w_full().gap(6.0).child(title)
    }

    fn section(self, title: &str, samples: &[Sample]) -> El {
        let lines = samples.iter().map(|sample| {
            let image = self.image(sample, STRIP_HEIGHT, self.dark);
            self.line(sample.name, bar(self.dark).grow(1.0).child(image))
        });
        self.block(title).children(lines)
    }

    fn places(self, [menu_bar, taskbar, floating]: &[Sample; 3]) -> El {
        // A light menu bar and a dark taskbar, the gauges at their right as there.
        let end = |sample, height, dark| {
            let bar = bar(dark).grow(1.0).h(height).child(spacer());
            bar.child(self.image(sample, height, dark))
        };
        let card = widget::card(tok::theme(self.dark))
            .h(widget::HEIGHT)
            .padding(widget::PADDING)
            .child(self.image(floating, widget::HEIGHT, self.dark));
        self.block("Places")
            .child(self.line(menu_bar.name, end(menu_bar, STRIP_HEIGHT, false)))
            .child(self.line(taskbar.name, end(taskbar, TASKBAR_HEIGHT, true)))
            .child(self.line(floating.name, card))
    }
}

/// A plain strip that stands for a menu bar or taskbar.
fn bar(dark: bool) -> El {
    let fill = if dark { 0x0f1012 } else { 0xe9e9ec };
    row()
        .h(STRIP_HEIGHT)
        .center_y()
        .padding(8.0)
        .radius(radius::LG)
        .fill(Color::srgb(fill))
}
