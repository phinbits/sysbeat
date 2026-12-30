use std::io;
use std::time::Instant;

use crate::disk::{Activity, DiskMeter, Drive};
use crate::{Alert, Ask, DASH, Details, Graph, Info, Line, Meter, Part, Reading, format};

pub static INFO: Info = Info {
    key: "disk",
    name: "Disk",
    label: "DISK",
    icon: concat!(
        r#"<rect x="1.75" y="8.5" width="12.5" height="4.75" rx="1.25" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        r#"<path d="M2.1 9L4 3.75A1.25 1.25 0 0 1 5.2 2.75h5.6A1.25 1.25 0 0 1 12 3.75L13.9 9M11.25 10.9h.01" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
    ),
    graph: Graph::LevelAndNote,
    // Too slow for a chart of a minute or less.
    parts: &[Part::Label, Part::Value, Part::Bar, Part::Pie],
    alert: Some(Alert {
        limits: &[80, 90, 95],
        below: false,
        title: "Disk is almost full",
        text: "{} used.",
    }),
    outline: |_| lines(Vec::new()),
    start: &|| {
        Ok(Box::new(
            DiskMeter::new(Instant::now()).map_err(io::Error::other)?,
        ))
    },
    ..Info::PERCENT
};

impl Meter for DiskMeter {
    fn read(&mut self, ask: Ask) -> io::Result<Reading> {
        let Some(disk) = self.usage(ask.now, ask.full) else {
            return Err(io::Error::other("the system's disk isn't listed"));
        };
        Ok(Reading {
            detail: ask.full.then(|| format::disk(disk.used, disk.total)),
            note: ask.full.then(|| activity(disk.activity)),
            pending: ask.full && disk.activity.is_none(),
            brief: !ask.full,
            ..Reading::percent(disk.percent())
        })
    }

    fn details(&mut self, ask: Ask) -> Details {
        Details {
            lines: lines(self.drives(ask.now)),
            pending: false,
        }
    }
}

fn activity(activity: Option<Activity>) -> String {
    let rate = |bytes: Option<f64>| bytes.map_or_else(|| DASH.to_owned(), format::rate);
    let read = rate(activity.map(|a| a.read));
    let written = rate(activity.map(|a| a.written));
    format!("Read {read}   Write {written}")
}

fn lines(drives: Vec<Drive>) -> Vec<Line> {
    let mut lines = vec![Line::Caption("Drives".to_owned())];
    lines.extend(drives.into_iter().map(|drive| {
        let free = format::disk_size(drive.total.saturating_sub(drive.used));
        Line::Level {
            name: drive.name,
            text: format!("{free} free"),
            percent: Some((drive.used as f64 / drive.total as f64 * 100.0) as f32),
        }
    }));
    if lines.len() == 1 {
        lines.push(Line::Level {
            name: String::new(),
            text: String::new(),
            percent: None,
        });
    }
    lines
}
