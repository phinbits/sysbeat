use std::io;

use sysinfo::System;

use super::{add_processes, process_lines};
use crate::memory;
use crate::process::{Process, Processes, SortBy};
use crate::{Alert, Ask, Details, Info, Line, Meter, Place, Reading, Toggle, format};

const PROCESSES: usize = 0;
/// How many parts the system tells apart.
const PARTS: usize = 4;

pub static INFO: Info = Info {
    key: "memory",
    name: "Memory",
    label: "MEM",
    icon: concat!(
        r#"<rect x="1.5" y="4.25" width="13" height="6" rx="1" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        r#"<path d="M5 6.5v1.5M8 6.5v1.5M11 6.5v1.5M4 10.25v2M6.67 10.25v2M9.33 10.25v2M12 10.25v2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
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
        title: "Memory usage is high",
        text: "At {}.",
    }),
    outline: |toggles| {
        let mut lines = vec![Line::blank(); PARTS];
        if toggles.has(PROCESSES) {
            lines.extend(process_lines(None, size_text));
        }
        lines
    },
    start: &|| Ok(Box::new(Memory::new()?)),
    ..Info::PERCENT
};

struct Memory {
    system: System,
    processes: Processes,
}

impl Memory {
    fn new() -> io::Result<Self> {
        Ok(Self {
            system: System::new().map_err(io::Error::other)?,
            processes: Processes::new().map_err(io::Error::other)?,
        })
    }
}

impl Meter for Memory {
    fn read(&mut self, ask: Ask) -> io::Result<Reading> {
        self.system.refresh_memory();
        let (used, total) = (self.system.used_memory(), self.system.total_memory());
        let percent = (total > 0).then_some((used as f64 / total as f64 * 100.0) as f32);
        Ok(Reading {
            detail: (ask.full && total > 0).then(|| format::memory(used, total)),
            brief: !ask.full,
            ..Reading::percent(percent)
        })
    }

    fn details(&mut self, ask: Ask) -> Details {
        let parts = memory::parts().into_iter();
        let mut lines: Vec<Line> = parts
            .map(|p| Line::fact(p.name, Some(format::size(p.bytes))))
            .collect();
        lines.resize(PARTS, Line::blank());
        let mut details = Details {
            lines,
            pending: false,
        };
        if ask.toggles.has(PROCESSES) {
            let list = (SortBy::Memory, size_text as fn(&Process) -> String);
            add_processes(&mut details, &mut self.processes, list);
        }
        details
    }
}

fn size_text(process: &Process) -> String {
    format::size(process.memory)
}
