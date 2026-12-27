use std::fmt::Display;
use std::time::Instant;

use sysinfo::{Error, System};

use crate::battery::{self, Battery};
use crate::disk::{Disk, DiskMeter};
use crate::gpu::GpuMeter;
use crate::network::{NetworkMeter, Traffic};

/// One reading of everything. A `None` is unreadable, or needs a second reading to compare with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub cpu_percent: Option<f32>,
    pub gpu_percent: Option<f32>,
    pub memory_used: u64,
    pub memory_total: u64,
    pub network: Option<Traffic>,
    pub disk: Option<Disk>,
    /// `None` on a machine without one.
    pub battery: Option<Battery>,
}

impl Sample {
    pub fn memory_percent(&self) -> Option<f32> {
        (self.memory_total > 0)
            .then_some((self.memory_used as f64 / self.memory_total as f64 * 100.0) as f32)
    }
}

pub struct Sampler {
    system: System,
    primed: bool,
    // A machine without a readable GPU, say, still has the rest to show.
    gpu: Option<GpuMeter>,
    network: Option<NetworkMeter>,
    disk: Option<DiskMeter>,
}

impl Sampler {
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            system: System::new()?,
            primed: false,
            gpu: logged("GPU", GpuMeter::new()),
            network: logged("network", NetworkMeter::new()),
            disk: logged("disk", DiskMeter::new(Instant::now())),
        })
    }

    pub fn read(&mut self) -> Sample {
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        let now = Instant::now();
        let cpu_percent = self
            .primed
            .then(|| self.system.global_cpu_usage().clamp(0.0, 100.0));
        self.primed = true;
        let gpu = self.gpu.as_mut().map(GpuMeter::read);
        let network = self.network.as_mut().map(|n| n.read(now));
        Sample {
            cpu_percent,
            gpu_percent: gpu.and_then(|read| logged("GPU", read)).flatten(),
            memory_used: self.system.used_memory(),
            memory_total: self.system.total_memory(),
            network: network.and_then(|read| logged("network", read)).flatten(),
            disk: self.disk.as_mut().and_then(|d| d.read(now)),
            battery: battery::read(),
        }
    }
}

fn logged<T, E: Display>(what: &str, result: Result<T, E>) -> Option<T> {
    result
        .inspect_err(|error| eprintln!("sysbeat: {what}: {error}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_read_has_memory_but_no_cpu() {
        let mut sampler = Sampler::new().unwrap();
        let first = sampler.read();
        assert_eq!(first.cpu_percent, None);
        assert!(first.memory_total > 0);
        assert!(first.memory_used > 0 && first.memory_used <= first.memory_total);
        assert!(first.disk.is_some());
        let second = sampler.read();
        assert!(second.cpu_percent.is_some() && second.network.is_some());
    }

    #[test]
    fn memory_percent_is_unknown_without_a_total() {
        assert_eq!(Sample::default().memory_percent(), None);
    }
}
