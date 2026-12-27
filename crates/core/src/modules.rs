//! The modules that come with the app. Each file has everything about one.

mod battery;
mod cpu;
mod disk;
mod gpu;
mod memory;
mod network;

use crate::process::{Process, Processes, SortBy};
use crate::{Details, Line, Module};

/// How many processes a list has.
const TOP: usize = 5;

impl Module {
    pub const CPU: Self = Self::new(&cpu::INFO);
    pub const GPU: Self = Self::new(&gpu::INFO);
    pub const MEMORY: Self = Self::new(&memory::INFO);
    pub const NETWORK: Self = Self::new(&network::INFO);
    pub const DISK: Self = Self::new(&disk::INFO);
    pub const BATTERY: Self = Self::new(&battery::INFO);

    /// In the order they show until the user changes it.
    pub const BUILT_IN: [Self; 6] = [
        Self::CPU,
        Self::GPU,
        Self::MEMORY,
        Self::NETWORK,
        Self::DISK,
        Self::BATTERY,
    ];

    /// Those that this machine has.
    pub fn here() -> Vec<Self> {
        let mut modules = Self::BUILT_IN.to_vec();
        modules.retain(|m| *m != Self::BATTERY || crate::battery::read().is_some());
        modules
    }
}

/// The largest processes, or room for them while there is no list.
fn process_lines(list: Option<&[Process]>, value: fn(&Process) -> String) -> Vec<Line> {
    let list = list.unwrap_or_default().iter();
    let mut lines = vec![Line::Caption("Top processes".to_owned())];
    lines.extend(list.map(|p| Line::fact(p.name.clone(), Some(value(p)))));
    lines.resize(lines.len().max(TOP + 1), Line::blank());
    lines
}

fn add_processes(
    details: &mut Details,
    processes: &mut Processes,
    (by, value): (SortBy, fn(&Process) -> String),
) {
    let list = processes
        .top(by, TOP)
        .inspect_err(|error| eprintln!("sysbeat: processes: {error}"));
    details.pending |= matches!(list, Ok(None));
    let list = list.ok().flatten();
    details.lines.extend(process_lines(list.as_deref(), value));
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::{Ask, Flags, Reading};

    fn toggles(module: Module, on: bool) -> Flags {
        (0..module.toggles.len()).filter(|_| on).collect()
    }

    /// Reads twice, as those that compare readings need.
    fn read(module: Module) -> (Reading, Details) {
        let mut meter = (module.start)().unwrap();
        let mut ask = Ask {
            now: Instant::now(),
            // No requests to outside servers from a test.
            toggles: toggles(module, false),
            full: true,
        };
        meter.read(ask).unwrap();
        std::thread::sleep(Duration::from_millis(250));
        ask.now = Instant::now();
        (meter.read(ask).unwrap(), meter.details(ask))
    }

    #[test]
    fn every_module_here_reads() {
        for module in Module::here() {
            let (reading, _) = read(module);
            assert!(!reading.pending, "{module:?}");
            let may_be_missing = module == Module::GPU;
            assert!(reading.levels[0].is_some() || may_be_missing, "{module:?}");
        }
    }

    #[test]
    fn a_panel_opens_with_the_lines_it_will_have() {
        for module in Module::here() {
            let (_, details) = read(module);
            let outline = (module.outline)(toggles(module, false));
            let kinds =
                |lines: &[Line]| lines.iter().map(std::mem::discriminant).collect::<Vec<_>>();
            // There may be more drives than the one that is certain.
            let count = outline.len();
            assert!(details.lines.len() >= count, "{module:?}");
            assert_eq!(
                kinds(&outline),
                kinds(&details.lines[..count]),
                "{module:?}"
            );
        }
    }

    #[test]
    fn keys_and_defaults_are_sound() {
        for module in Module::BUILT_IN {
            let same = Module::BUILT_IN.iter().filter(|m| m.key == module.key);
            assert_eq!(same.count(), 1);
            assert!(
                module
                    .default_parts
                    .iter()
                    .all(|p| module.parts.contains(p))
            );
            assert!(module.toggles.len() <= 32);
        }
    }
}
