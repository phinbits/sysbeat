use std::io;

#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    pub name: String,
    /// Counted as the system's own monitor does: of one core on macOS, of all of them on Windows.
    pub cpu_percent: f32,
    pub memory: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SortBy {
    Cpu,
    Memory,
}

pub struct Processes(source::Processes);

impl Processes {
    pub fn new() -> Result<Self, sysinfo::Error> {
        source::Processes::new().map(Self)
    }

    /// The `count` largest. `None` when there is nothing to compare with yet: ask again shortly.
    pub fn top(&mut self, by: SortBy, count: usize) -> io::Result<Option<Vec<Process>>> {
        Ok(self.0.read()?.map(|all| largest(all, by, count)))
    }
}

fn largest(mut all: Vec<Process>, by: SortBy, count: usize) -> Vec<Process> {
    all.sort_by(|a, b| match by {
        SortBy::Cpu => b.cpu_percent.total_cmp(&a.cpu_percent),
        SortBy::Memory => b.memory.cmp(&a.memory),
    });
    all.truncate(count);
    all
}

/// `ps` may look at every process. Without its rights, those of other users would be missing,
/// the window server among them.
#[cfg(target_os = "macos")]
mod source {
    use std::io;
    use std::process::{Command, Stdio};

    use super::Process;

    pub struct Processes;

    impl Processes {
        pub fn new() -> Result<Self, sysinfo::Error> {
            Ok(Self)
        }

        pub fn read(&mut self) -> io::Result<Option<Vec<Process>>> {
            let output = Command::new("/bin/ps")
                .args(["-Aceo", "pcpu=,rss=,comm="])
                .env("LC_ALL", "C")
                .stderr(Stdio::null())
                .output()?;
            let processes: Vec<Process> = String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(super::parse)
                .collect();
            if processes.is_empty() {
                return Err(io::Error::other(format!("ps: {}", output.status)));
            }
            Ok(Some(processes))
        }
    }
}

/// "  1.4 116720 Some App": percent of a core, KiB of memory, name.
#[cfg(any(target_os = "macos", test))]
fn parse(line: &str) -> Option<Process> {
    let (cpu, rest) = line.trim().split_once(' ')?;
    let (kib, name) = rest.trim_start().split_once(' ')?;
    Some(Process {
        name: name.trim_start().to_owned(),
        cpu_percent: cpu.parse().ok()?,
        memory: kib.parse::<u64>().ok()? * 1024,
    })
}

#[cfg(not(target_os = "macos"))]
mod source {
    use std::io;
    use std::time::{Duration, Instant};

    use sysinfo::{Error, ProcessRefreshKind, ProcessesToUpdate, System};

    use super::Process;

    /// A load since an older reading than this would say little about now.
    const STALE: Duration = Duration::from_secs(10);

    pub struct Processes {
        system: System,
        cores: f32,
        read_at: Option<Instant>,
    }

    impl Processes {
        pub fn new() -> Result<Self, Error> {
            let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
            Ok(Self {
                system: System::new()?,
                cores: cores as f32,
                read_at: None,
            })
        }

        pub fn read(&mut self) -> io::Result<Option<Vec<Process>>> {
            let kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
            self.system
                .refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
            let comparable = self.read_at.is_some_and(|at| at.elapsed() < STALE);
            self.read_at = Some(Instant::now());
            let processes = self.system.processes().values();
            // Process 0 is the idle time on Windows.
            let processes = processes.filter(|p| p.pid().as_u32() != 0);
            Ok(comparable.then(|| {
                processes
                    .map(|p| Process {
                        name: p.name().to_string_lossy().into_owned(),
                        cpu_percent: p.cpu_usage() / self.cores,
                        memory: p.memory(),
                    })
                    .collect()
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_ps_keeps_spaces_in_names() {
        let process = parse("  1.4 116720 Google Chrome Helper").unwrap();
        assert_eq!(process.name, "Google Chrome Helper");
        assert_eq!((process.cpu_percent, process.memory), (1.4, 116720 * 1024));
        assert_eq!(parse("ps: illegal option"), None);
    }

    #[test]
    fn the_largest_come_first() {
        let process = |name: &str, cpu_percent, memory| Process {
            name: name.into(),
            cpu_percent,
            memory,
        };
        let all = vec![
            process("a", 1.0, 30),
            process("b", 9.0, 10),
            process("c", 5.0, 20),
        ];
        let names = |by| {
            let top = largest(all.clone(), by, 2);
            top.into_iter().map(|p| p.name).collect::<Vec<_>>()
        };
        assert_eq!(names(SortBy::Cpu), ["b", "c"]);
        assert_eq!(names(SortBy::Memory), ["a", "c"]);
    }

    #[test]
    fn this_machine_has_processes() {
        let mut processes = Processes::new().unwrap();
        let mut top = || processes.top(SortBy::Memory, 5).unwrap();
        let list = top().or_else(top).unwrap();
        assert_eq!(list.len(), 5);
        assert!(list.iter().all(|p| p.memory > 0 && !p.name.is_empty()));
    }
}
