//! Fixed states for snapshots: `--snap popup.png --scene busy`.

use sysbeat_core::{Activity, Battery, Disk, Power, Sample, Traffic};

use crate::popup::{Page, Popup};

type Scene = (&'static str, fn(&mut Popup));

pub const ALL: [Scene; 4] = [
    ("busy", busy),
    ("no-battery", |popup| {
        popup.fill((0..61).map(|i| Sample {
            battery: None,
            gpu_percent: None,
            ..sample(i)
        }));
    }),
    ("settings", |popup| {
        busy(popup);
        popup.show(Page::Settings);
    }),
    ("settings-unsaved", |popup| {
        busy(popup);
        popup.show(Page::Settings);
        popup.save_error =
            Some("Not saved: can't save preferences: No space left on device".into());
    }),
];

/// Two minutes of load.
fn busy(popup: &mut Popup) {
    popup.fill((0..61).map(sample));
}

fn sample(i: u64) -> Sample {
    let t = i as f32;
    let wave = (t * 0.35).sin() * 22.0 + (t * 0.9).cos() * 11.0;
    let burst = f64::from((t * 0.2).sin().max(0.0));
    Sample {
        cpu_percent: Some(48.0 + wave),
        gpu_percent: Some(30.0 - wave / 2.0),
        memory_used: (10 << 30) + (i << 25),
        memory_total: 16 << 30,
        network: Some(Traffic {
            down: burst * 9e6 + 2e5,
            up: f64::from(wave.abs()) * 6e4,
        }),
        disk: Some(Disk {
            used: 312_000_000_000,
            total: 494_000_000_000,
            activity: Some(Activity {
                read: burst * 4e7,
                written: 2.4e6,
            }),
        }),
        battery: Some(Battery {
            percent: 80.0,
            power: Power::Charging {
                minutes_to_full: Some(80),
            },
        }),
    }
}
