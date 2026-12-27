use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sysinfo::{DiskRefreshKind, Disks, Error};

use crate::rate::RateMeter;

/// macOS works out free space in a system daemon, and it changes slowly.
const SPACE_INTERVAL: Duration = Duration::from_secs(30);

/// The disk the system runs from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disk {
    pub used: u64,
    pub total: u64,
    /// Bytes per second. `None` until two reads exist, or when not asked for.
    pub activity: Option<Activity>,
}

/// Any drive with files on it, the system's own included.
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub name: String,
    pub used: u64,
    pub total: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Activity {
    pub read: f64,
    pub written: f64,
}

impl Disk {
    pub fn percent(&self) -> Option<f32> {
        (self.total > 0).then_some((self.used as f64 / self.total as f64 * 100.0) as f32)
    }
}

pub struct DiskMeter {
    disks: Disks,
    system: PathBuf,
    listed_at: Instant,
    rates: RateMeter<()>,
}

impl DiskMeter {
    pub fn new(now: Instant) -> Result<Self, Error> {
        Ok(Self {
            disks: list()?,
            system: system_mount(),
            listed_at: now,
            rates: RateMeter::new(),
        })
    }

    /// `None` when the system disk isn't listed. Its activity costs a request of its own, so only
    /// when `busy` asks for it.
    pub fn usage(&mut self, now: Instant, busy: bool) -> Option<Disk> {
        self.renew(now);
        let mut disks = self.disks.iter_mut();
        let disk = disks.find(|d| d.mount_point() == self.system)?;
        if busy {
            disk.refresh_specifics(DiskRefreshKind::nothing().with_io_usage());
        } else {
            // The next activity must not be an average since long ago.
            self.rates = RateMeter::new();
        }
        let io = disk.usage();
        let counters = [((), [io.total_read_bytes, io.total_written_bytes])];
        let rates = busy.then(|| self.rates.update(now, counters)).flatten();
        Some(Disk {
            used: disk.total_space().saturating_sub(disk.available_space()),
            total: disk.total_space(),
            activity: rates.map(|[read, written]| Activity { read, written }),
        })
    }

    /// Every drive, the system's first, as of at most `SPACE_INTERVAL` ago.
    pub fn drives(&mut self, now: Instant) -> Vec<Drive> {
        self.renew(now);
        let mut drives: Vec<_> = self
            .disks
            .iter()
            .filter(|d| d.total_space() > 0 && is_drive(d.mount_point()))
            .collect();
        drives.sort_by_key(|d| (d.mount_point() != self.system, d.mount_point()));
        let drives = drives.into_iter().map(|disk| Drive {
            name: drive_name(&disk.name().to_string_lossy(), disk.mount_point()),
            used: disk.total_space().saturating_sub(disk.available_space()),
            total: disk.total_space(),
        });
        drives.collect()
    }

    /// Lists the disks anew once their free space is old. Asking those of the last list again isn't
    /// enough: macOS keeps answering for each with what it said first.
    fn renew(&mut self, now: Instant) {
        if now.duration_since(self.listed_at) < SPACE_INTERVAL {
            return;
        }
        self.listed_at = now;
        match list() {
            Ok(disks) => self.disks = disks,
            Err(error) => eprintln!("sysbeat: disks: {error}"),
        }
    }
}

fn list() -> Result<Disks, Error> {
    Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing().with_storage())
}

/// macOS splits its own disk into volumes that all report the same space.
fn is_drive(mount: &Path) -> bool {
    !mount.starts_with("/System/Volumes")
}

/// "Data (D:)" on Windows, where a drive may have no name of its own. "Backup" elsewhere.
fn drive_name(name: &str, mount: &Path) -> String {
    let mount = mount.to_string_lossy();
    let mount = mount.trim_end_matches('\\');
    match (name, cfg!(windows)) {
        ("", _) => mount.to_owned(),
        (name, true) => format!("{name} ({mount})"),
        (name, false) => name.to_owned(),
    }
}

fn system_mount() -> PathBuf {
    #[cfg(windows)]
    let mount = std::env::var("SystemDrive").map_or("C:\\".into(), |drive| drive + "\\");
    #[cfg(not(windows))]
    let mount = "/";
    mount.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_system_disk_and_its_activity() {
        let start = Instant::now();
        let mut meter = DiskMeter::new(start).unwrap();
        let first = meter.usage(start, true).unwrap();
        assert!(first.used > 0 && first.used < first.total);
        assert_eq!(first.activity, None);
        assert!(meter.disks.iter().any(|d| d.usage().total_read_bytes > 0));
        let second = meter.usage(start + Duration::from_secs(1), true).unwrap();
        assert!(second.activity.is_some());
        let drives = meter.drives(start);
        assert_eq!(drives[0].total, first.total);
        assert!(drives.iter().all(|d| !d.name.is_empty()));
    }

    #[test]
    fn free_space_is_asked_for_anew_but_not_often() {
        let start = Instant::now();
        let mut meter = DiskMeter::new(start).unwrap();
        meter.usage(start + SPACE_INTERVAL / 2, false).unwrap();
        meter.drives(start + SPACE_INTERVAL / 2);
        assert_eq!(meter.listed_at, start);
        let later = start + SPACE_INTERVAL;
        meter.drives(later);
        meter.usage(later + SPACE_INTERVAL / 2, true).unwrap();
        assert_eq!(meter.listed_at, later);
    }
}
