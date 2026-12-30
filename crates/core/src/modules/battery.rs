use std::io;
use std::time::Duration;

use crate::battery::{self, Battery, Power};
use crate::health::{self, Health};
use crate::{Alert, Ask, Details, Graph, Info, Line, Meter, Part, Reading, format};

pub static INFO: Info = Info {
    key: "battery",
    name: "Battery",
    label: "BAT",
    icon: concat!(
        r#"<rect x="1.25" y="4.5" width="11.5" height="7" rx="1.75" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        r#"<rect x="3.25" y="6.5" width="5" height="3" rx="0.5" fill="currentColor"/>"#,
        r#"<path d="M14.75 7v2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
    ),
    graph: Graph::Level,
    // Too slow for a chart of a minute or less.
    parts: &[Part::Label, Part::Value, Part::Bar, Part::Pie],
    alert: Some(Alert {
        limits: &[10, 20, 30],
        below: true,
        title: "Battery is low",
        text: "{} left.",
    }),
    pace: Duration::from_secs(10),
    outline: |_| lines(None),
    start: &|| Ok(Box::new(Meters)),
    ..Info::PERCENT
};

struct Meters;

impl Meter for Meters {
    fn read(&mut self, ask: Ask) -> io::Result<Reading> {
        let battery = battery::read();
        let in_use = battery.is_some_and(|b| matches!(b.power, Power::OnBattery { .. }));
        Ok(Reading {
            detail: battery.filter(|_| ask.full).map(state),
            brief: !ask.full,
            calm: !in_use,
            ..Reading::percent(battery.map(|b| b.percent))
        })
    }

    fn details(&mut self, _: Ask) -> Details {
        Details {
            lines: lines(health::read()),
            pending: false,
        }
    }
}

fn state(battery: Battery) -> String {
    let (state, minutes, end) = match battery.power {
        Power::Charging { minutes_to_full } => ("Charging", minutes_to_full, "to full"),
        Power::OnBattery { minutes_left } => ("On battery", minutes_left, "left"),
        Power::PluggedIn => ("Plugged in", None, ""),
    };
    minutes.map_or_else(
        || state.to_owned(),
        |m| format!("{} {end}", format::minutes(m)),
    )
}

fn lines(health: Option<Health>) -> Vec<Line> {
    let watts = health.and_then(|h| h.watts);
    let power = Line::fact("Power", watts.map(|w| format!("{w:+.1} W")));
    // Windows doesn't tell the others.
    if cfg!(windows) {
        return vec![power];
    }
    let percent = health.and_then(|h| h.percent);
    let cycles = health.and_then(|h| h.cycles);
    vec![
        Line::fact("Health", percent.map(|p| format!("{p:.0}%"))),
        Line::fact("Charge cycles", cycles.map(|c| c.to_string())),
        power,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battery_says_what_it_is_doing() {
        let state = |power| {
            state(Battery {
                percent: 50.0,
                power,
            })
        };
        let minutes_left = Some(125);
        assert_eq!(state(Power::OnBattery { minutes_left }), "2 h 5 min left");
        let minutes_to_full = None;
        assert_eq!(state(Power::Charging { minutes_to_full }), "Charging");
    }
}
