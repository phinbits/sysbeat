use std::io;

use crate::gpu::GpuMeter;
use crate::{Alert, Ask, Info, Meter, Reading};

pub static INFO: Info = Info {
    key: "gpu",
    name: "GPU",
    label: "GPU",
    icon: concat!(
        r#"<rect x="1.5" y="3.75" width="13" height="7.5" rx="1.25" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        r#"<circle cx="8" cy="7.5" r="2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        r#"<path d="M4 11.25v2h5v-2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
    ),
    alert: Some(Alert {
        limits: &[80, 90, 95],
        below: false,
        title: "GPU usage is high",
        text: "At {}.",
    }),
    start: &|| {
        Ok(Box::new(Gpu {
            meter: GpuMeter::new()?,
            primed: false,
        }))
    },
    ..Info::PERCENT
};

struct Gpu {
    meter: GpuMeter,
    primed: bool,
}

impl Meter for Gpu {
    fn read(&mut self, _: Ask) -> io::Result<Reading> {
        let load = self.meter.read()?;
        let primed = std::mem::replace(&mut self.primed, true);
        Ok(Reading {
            // On Windows it compares two readings.
            pending: load.is_none() && !primed,
            ..Reading::percent(load)
        })
    }
}
