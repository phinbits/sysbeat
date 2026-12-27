use crate::{Battery, Disk, Gauge, Sample};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Module {
    Cpu,
    Gpu,
    Memory,
    Network,
    Disk,
    Battery,
}

impl Module {
    /// In display order.
    pub const ALL: [Self; 6] = [
        Self::Cpu,
        Self::Gpu,
        Self::Memory,
        Self::Network,
        Self::Disk,
        Self::Battery,
    ];

    /// Names the module in the settings file, so it must not change.
    pub fn key(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
            Self::Memory => "memory",
            Self::Network => "network",
            Self::Disk => "disk",
            Self::Battery => "battery",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::Memory => "Memory",
            Self::Network => "Network",
            Self::Disk => "Disk",
            Self::Battery => "Battery",
        }
    }

    /// Whether this machine has it at all, going by a reading.
    pub fn exists(self, sample: &Sample) -> bool {
        self != Self::Battery || sample.battery.is_some()
    }

    pub fn gauge(self, sample: &Sample) -> Gauge {
        match self {
            Self::Cpu => Gauge::percent("CPU", sample.cpu_percent),
            Self::Gpu => Gauge::percent("GPU", sample.gpu_percent),
            Self::Memory => Gauge::percent("MEM", sample.memory_percent()),
            Self::Network => Gauge::traffic("NET", sample.network),
            Self::Disk => Gauge::percent("DISK", sample.disk.as_ref().and_then(Disk::percent)),
            Self::Battery => {
                Gauge::percent("BAT", sample.battery.map(|Battery { percent, .. }| percent))
            }
        }
    }
}
