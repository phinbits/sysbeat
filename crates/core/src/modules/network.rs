use std::io;
use std::net::IpAddr;
use std::sync::{LazyLock, Mutex, PoisonError};

use crate::connection::Connection;
use crate::latency::Latency;
use crate::network::{NetworkMeter, local_address};
use crate::public_address::PublicAddress;
use crate::{
    ARROWS, Ask, Details, Flags, Graph, Info, Line, Meter, PER_SECOND, Part, Place, Reading,
    Toggle, Unit, format,
};

const LATENCY: usize = 2;
const PUBLIC_IP: usize = 3;

static TOGGLES: [Toggle; 4] = {
    let toggle = Toggle {
        key: "",
        name: "",
        on: false,
        place: Place::Gauge,
    };
    let mut toggles = [toggle; 4];
    toggles[ARROWS] = Toggle {
        key: "arrows",
        name: "Arrows",
        ..toggle
    };
    toggles[PER_SECOND] = Toggle {
        key: "per_second",
        name: "/s",
        ..toggle
    };
    toggles[LATENCY] = Toggle {
        key: "latency",
        name: "Latency",
        on: true,
        place: Place::Panel,
    };
    toggles[PUBLIC_IP] = Toggle {
        key: "public_ip",
        name: "Public IP",
        on: true,
        place: Place::Panel,
    };
    toggles
};

pub static INFO: Info = Info {
    key: "network",
    name: "Network",
    label: "NET",
    icon: concat!(
        r#"<circle cx="8" cy="8" r="6.25" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        r#"<ellipse cx="8" cy="8" rx="2.75" ry="6.25" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        r#"<path d="M1.75 8h12.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
    ),
    unit: Unit::Rate,
    graph: Graph::Rates,
    parts: &[Part::Value, Part::Chart],
    default_parts: &[Part::Value],
    width: 35.0,
    toggles: &TOGGLES,
    outline: |toggles| lines(toggles, Facts::default()),
    start: &|| Ok(Box::new(Network::new()?)),
    ..Info::PERCENT
};

/// Outlives the meter, so that opening the panel again doesn't send another request.
static PUBLIC_ADDRESS: LazyLock<Mutex<PublicAddress>> = LazyLock::new(Mutex::default);

struct Network {
    meter: NetworkMeter,
    connection: Connection,
    latency: Latency,
}

impl Network {
    fn new() -> io::Result<Self> {
        Ok(Self {
            meter: NetworkMeter::new()?,
            connection: Connection::default(),
            latency: Latency::default(),
        })
    }
}

impl Meter for Network {
    fn read(&mut self, ask: Ask) -> io::Result<Reading> {
        let traffic = self.meter.read(ask.now)?;
        Ok(Reading {
            levels: [traffic.map(|t| t.down as f32), traffic.map(|t| t.up as f32)],
            pending: traffic.is_none(),
            ..Reading::default()
        })
    }

    fn details(&mut self, ask: Ask) -> Details {
        let local = local_address();
        let latency = ask.toggles.has(LATENCY);
        let public = ask.toggles.has(PUBLIC_IP).then(|| {
            let mut address = PUBLIC_ADDRESS
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            address.get(local, ask.now)
        });
        let facts = Facts {
            totals: self.meter.totals(),
            connection: self.connection.name(local),
            latency: latency.then(|| self.latency.get(local, ask.now)).flatten(),
            local,
            public: public.flatten(),
        };
        Details {
            lines: lines(ask.toggles, facts),
            pending: false,
        }
    }
}

#[derive(Default)]
struct Facts {
    totals: Option<[u64; 2]>,
    connection: Option<String>,
    latency: Option<std::time::Duration>,
    local: Option<IpAddr>,
    public: Option<IpAddr>,
}

fn lines(toggles: Flags, facts: Facts) -> Vec<Line> {
    let address = |a: Option<IpAddr>| a.map(|a| a.to_string());
    let total = |direction: usize| facts.totals.map(|t| format::size(t[direction]));
    let latency = || Line::fact("Latency", facts.latency.map(format::latency));
    let public = || Line::fact("Public IP", address(facts.public));
    let mut lines = vec![
        Line::fact("Total download", total(0)),
        Line::fact("Total upload", total(1)),
        Line::fact("Connection", facts.connection.clone()),
    ];
    lines.extend(toggles.has(LATENCY).then(latency));
    lines.push(Line::fact("Local IP", address(facts.local)));
    lines.extend(toggles.has(PUBLIC_IP).then(public));
    lines
}
