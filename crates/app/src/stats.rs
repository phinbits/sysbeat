//! The popup's page of charts.

use rune::tok::{Theme, radius, space, type_};
use rune::{Color, El, canvas_with, col, el, row, spacer, text};
use sysbeat_core::{Battery, Disk, History, Module, Power, Sample, Traffic, format};

use crate::chart::{self, Series};
use crate::popup::{CONTENT_WIDTH, Paint};

const HEADING: f32 = 18.0;
const CHART: f32 = 44.0;
const LEVEL: f32 = 6.0;
const GAP: f32 = 6.0;
/// Bytes per second a network chart spans at least, so that idle chatter stays flat.
const QUIET_NETWORK: f64 = 10.0 * 1024.0;

pub fn modules(history: &History) -> impl Iterator<Item = Module> {
    let latest = history.latest().copied().unwrap_or_default();
    Module::ALL.into_iter().filter(move |m| m.exists(&latest))
}

pub fn height(module: Module) -> f32 {
    match module {
        Module::Cpu | Module::Gpu | Module::Memory | Module::Network => HEADING + GAP + CHART,
        Module::Disk => HEADING + GAP + LEVEL + GAP + HEADING,
        Module::Battery => HEADING + GAP + LEVEL,
    }
}

pub fn section(module: Module, history: &History, paint: Paint) -> El {
    let latest = history.latest().copied().unwrap_or_default();
    let gauge = module.gauge(&latest);
    let Paint { theme, accent } = paint;
    let value = gauge.value_text();
    let load = |percent: fn(&Sample) -> Option<f32>| {
        let points = chart::points(history, |s| Some(percent(s)? / 100.0));
        chart_box(vec![filled(points, accent)], theme)
    };
    let reading = match module {
        Module::Network => traffic(latest.network, paint),
        _ => text(value.clone()).font(type_::TITLE).color(theme.text),
    };
    let (detail, body) = match module {
        Module::Cpu => (None, load(|s| s.cpu_percent)),
        Module::Gpu => (None, load(|s| s.gpu_percent)),
        Module::Memory => {
            let detail = format::memory(latest.memory_used, latest.memory_total);
            let detail = (latest.memory_total > 0).then_some(detail);
            (detail, load(Sample::memory_percent))
        }
        Module::Network => (None, network(history, paint)),
        Module::Disk => {
            let detail = latest.disk.map(|d| format::disk(d.used, d.total));
            let percent = latest.disk.as_ref().and_then(Disk::percent);
            let body = col()
                .w_full()
                .gap(GAP)
                .child(level(percent, paint))
                .child(activity(latest.disk, theme));
            (detail, body)
        }
        Module::Battery => {
            let percent = latest.battery.map(|b| b.percent);
            let detail = latest.battery.map(battery_detail);
            (detail, level(percent, paint))
        }
    };
    let label = [Some(module.name().to_owned()), Some(value), detail.clone()];
    col()
        .key(module.key())
        .label(label.into_iter().flatten().collect::<Vec<_>>().join(", "))
        .w_full()
        .gap(GAP)
        .child(
            heading(module, detail.as_ref(), theme)
                .child(spacer())
                .child(reading),
        )
        .child(body)
}

fn heading(module: Module, detail: Option<&String>, theme: Theme) -> El {
    let heading = row()
        .w_full()
        .h(HEADING)
        .gap(space::S2)
        .center_y()
        .child(text(module.name()).font(type_::TITLE).color(theme.text));
    match detail {
        Some(detail) => heading.child(quiet(detail.clone(), theme)),
        None => heading,
    }
}

fn quiet(s: String, theme: Theme) -> El {
    text(s).font(type_::BODY).color(theme.text_secondary)
}

fn filled(points: chart::Points, color: Color) -> Series {
    Series {
        points,
        color,
        filled: true,
    }
}

fn chart_box(series: Vec<Series>, theme: Theme) -> El {
    let canvas = canvas_with(move |size, _| chart::shape(&series, size));
    el().w_full()
        .radius(radius::SM)
        .fill(theme.control_track)
        .child(canvas.w_full().h(CHART))
}

/// The rates, each in the colour of its line in the chart.
fn traffic(latest: Option<Traffic>, paint: Paint) -> El {
    let rate = |arrow: &str, bytes: Option<f64>| {
        let rate = bytes.map_or_else(|| "–".to_owned(), format::rate);
        text(format!("{arrow} {rate}")).font(type_::TITLE)
    };
    row()
        .gap(space::S3)
        .child(rate("↑", latest.map(|t| t.up)).color(paint.theme.text_secondary))
        .child(rate("↓", latest.map(|t| t.down)).color(paint.accent))
}

/// Both directions on one scale: the busiest moment shown.
fn network(history: &History, paint: Paint) -> El {
    let traffic = history.iter().filter_map(|s| s.network);
    let peak = traffic.fold(QUIET_NETWORK, |peak, t| peak.max(t.down).max(t.up));
    let points = |rate: fn(Traffic) -> f64| {
        chart::points(history, |s| Some((rate(s.network?) / peak) as f32))
    };
    let up = Series {
        points: points(|t| t.up),
        color: paint.theme.text_secondary,
        filled: false,
    };
    chart_box(
        vec![filled(points(|t| t.down), paint.accent), up],
        paint.theme,
    )
}

fn level(percent: Option<f32>, paint: Paint) -> El {
    let width = CONTENT_WIDTH * percent.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
    el().w_full()
        .h(LEVEL)
        .radius(LEVEL / 2.0)
        .fill(paint.theme.control_track)
        .child(
            el().size(width, LEVEL)
                .radius(LEVEL / 2.0)
                .fill(paint.accent),
        )
}

fn activity(disk: Option<Disk>, theme: Theme) -> El {
    let activity = disk.and_then(|d| d.activity);
    let rate = |bytes: Option<f64>| bytes.map_or_else(|| "–".to_owned(), format::rate);
    row()
        .w_full()
        .h(HEADING)
        .center_y()
        .gap(space::S3)
        .child(quiet(
            format!("Read {}", rate(activity.map(|a| a.read))),
            theme,
        ))
        .child(quiet(
            format!("Write {}", rate(activity.map(|a| a.written))),
            theme,
        ))
}

fn battery_detail(battery: Battery) -> String {
    let (state, minutes, end) = match battery.power {
        Power::Charging { minutes_to_full } => ("Charging", minutes_to_full, "to full"),
        Power::OnBattery { minutes_left } => ("On battery", minutes_left, "left"),
        Power::PluggedIn => ("Plugged in", None, ""),
    };
    minutes.map_or_else(
        || state.to_owned(),
        |m| format!("{state}, {} {end}", format::minutes(m)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battery_says_what_it_is_doing() {
        let detail = |power| {
            battery_detail(Battery {
                percent: 50.0,
                power,
            })
        };
        let minutes_left = Some(125);
        assert_eq!(
            detail(Power::OnBattery { minutes_left }),
            "On battery, 2 h 5 min left"
        );
        let minutes_to_full = None;
        assert_eq!(detail(Power::Charging { minutes_to_full }), "Charging");
    }
}
