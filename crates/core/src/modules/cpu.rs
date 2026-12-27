use std::io;

use sysinfo::System;

use super::{add_processes, process_lines};
use crate::process::{Process, Processes, SortBy};
use crate::{Alert, Ask, Details, Info, Line, Meter, Place, Reading, Toggle, format};

const PROCESSES: usize = 0;

pub static INFO: Info = Info {
    key: "cpu",
    name: "CPU",
    label: "CPU",
    icon: concat!(
        r#"<rect x="4" y="4" width="8" height="8" rx="1.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        r#"<path d="M6.75 6.75h2.5v2.5h-2.5ZM6.25 1.75V4M9.75 1.75V4M6.25 12v2.25M9.75 12v2.25M1.75 6.25H4M1.75 9.75H4M12 6.25h2.25M12 9.75h2.25" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
    ),
    toggles: &[Toggle {
        key: "processes",
        name: "Top processes",
        on: true,
        place: Place::Panel,
    }],
    alert: Some(Alert {
        limits: &[80, 90, 95],
        below: false,
        title: "CPU usage is high",
        text: "At {}.",
    }),
    outline: |toggles| {
        let mut lines = lines(Vec::new());
        if toggles.has(PROCESSES) {
            lines.extend(process_lines(None, load_text));
        }
        lines
    },
    start: &|| Ok(Box::new(Cpu::new()?)),
    ..Info::PERCENT
};

struct Cpu {
    system: System,
    /// A load is a difference between two readings.
    primed: bool,
    processes: Processes,
}

impl Cpu {
    fn new() -> io::Result<Self> {
        Ok(Self {
            system: System::new().map_err(io::Error::other)?,
            primed: false,
            processes: Processes::new().map_err(io::Error::other)?,
        })
    }
}

impl Meter for Cpu {
    fn read(&mut self, _: Ask) -> io::Result<Reading> {
        self.system.refresh_cpu_usage();
        let load = self.system.global_cpu_usage().clamp(0.0, 100.0);
        let primed = std::mem::replace(&mut self.primed, true);
        Ok(Reading {
            pending: !primed,
            ..Reading::percent(primed.then_some(load))
        })
    }

    fn details(&mut self, ask: Ask) -> Details {
        let cores = self.system.cpus().iter().map(|c| c.usage()).collect();
        let mut details = Details {
            lines: lines(cores),
            pending: false,
        };
        if ask.toggles.has(PROCESSES) {
            let list = (SortBy::Cpu, load_text as fn(&Process) -> String);
            add_processes(&mut details, &mut self.processes, list);
        }
        details
    }
}

fn lines(cores: Vec<f32>) -> Vec<Line> {
    let known = !cores.is_empty();
    let mut lines = vec![Line::Bars(cores)];
    if !cfg!(windows) {
        let load = System::load_average().ok().filter(|_| known);
        let load = load.map(|l| [l.one, l.five, l.fifteen].map(|v| format!("{v:.2}")));
        lines.push(Line::fact("Load average", load.map(|l| l.join("  "))));
    }
    let uptime = System::uptime().ok().filter(|_| known);
    let uptime = uptime.map(format::uptime);
    lines.push(Line::fact("Up for", uptime));
    lines
}

fn load_text(process: &Process) -> String {
    format!("{:.1}%", process.cpu_percent)
}
