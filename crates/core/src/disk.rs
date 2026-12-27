use std::path::PathBuf;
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
    /// Bytes per second. `None` until two reads exist.
    pub activity: Option<Activity>,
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
    space_read_at: Instant,
    rates: RateMeter<()>,
}

impl DiskMeter {
    pub fn new(now: Instant) -> Result<Self, Error> {
        let refresh = DiskRefreshKind::nothing().with_storage().with_io_usage();
        Ok(Self {
            disks: Disks::new_with_refreshed_list_specifics(refresh)?,
            system: system_mount(),
            space_read_at: now,
            rates: RateMeter::new(),
        })
    }

    /// `None` when the system disk isn't listed.
    pub fn read(&mut self, now: Instant) -> Option<Disk> {
        let mut disks = self.disks.iter_mut();
        let disk = disks.find(|d| d.mount_point() == self.system)?;
        let mut refresh = DiskRefreshKind::nothing().with_io_usage();
        if now.duration_since(self.space_read_at) >= SPACE_INTERVAL {
            refresh = refresh.with_storage();
            self.space_read_at = now;
        }
        disk.refresh_specifics(refresh);
        let io = disk.usage();
        let counters = [((), [io.total_read_bytes, io.total_written_bytes])];
        let rates = self.rates.update(now, counters);
        Some(Disk {
            used: disk.total_space().saturating_sub(disk.available_space()),
            total: disk.total_space(),
            activity: rates.map(|[read, written]| Activity { read, written }),
        })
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
        let first = meter.read(start).unwrap();
        assert!(first.used > 0 && first.used < first.total);
        assert_eq!(first.activity, None);
        assert!(meter.disks.iter().any(|d| d.usage().total_read_bytes > 0));
        let second = meter.read(start + Duration::from_secs(1)).unwrap();
        assert!(second.activity.is_some());
    }
}
