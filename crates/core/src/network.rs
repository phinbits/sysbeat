use std::io;
use std::net::{IpAddr, UdpSocket};
use std::time::Instant;

use crate::rate::RateMeter;

/// Bytes per second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traffic {
    pub down: f64,
    pub up: f64,
}

struct Interface {
    name: String,
    hardware: bool,
    /// Received, sent.
    bytes: [u64; 2],
}

pub struct NetworkMeter {
    source: source::Interfaces,
    totals: Option<[u64; 2]>,
    rates: RateMeter<String>,
}

impl NetworkMeter {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            source: source::Interfaces::new()?,
            totals: None,
            rates: RateMeter::new(),
        })
    }

    pub fn read(&mut self, now: Instant) -> io::Result<Option<Traffic>> {
        let counted = counted(self.source.read()?);
        let total = |direction: usize| counted.iter().map(|i| i.bytes[direction]).sum();
        self.totals = Some([total(0), total(1)]);
        let rates = self
            .rates
            .update(now, counted.into_iter().map(|i| (i.name, i.bytes)));
        Ok(rates.map(|[down, up]| Traffic { down, up }))
    }

    /// Bytes received and sent since the system started, as of the last read.
    pub fn totals(&self) -> Option<[u64; 2]> {
        self.totals
    }
}

/// This machine's address on the network it reaches the internet through, which is a VPN's own
/// while one takes all traffic. `None` when offline.
pub fn local_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // Sends nothing: connecting a UDP socket only picks the route. The address is one reserved
    // for documentation.
    socket.connect("192.0.2.1:9").ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_unspecified()).then_some(address)
}

/// Traffic on a virtual adapter (VPN, WSL, a bridge) also crosses a hardware one, so counting both
/// would count it twice. Virtual ones only count when there is no hardware one, as in some VMs.
fn counted(mut interfaces: Vec<Interface>) -> Vec<Interface> {
    if interfaces.iter().any(|i| i.hardware) {
        interfaces.retain(|i| i.hardware);
    }
    interfaces
}

#[cfg(not(windows))]
mod source {
    use std::io;

    use sysinfo::Networks;

    use super::Interface;

    /// How macOS and Linux name Ethernet, Wi-Fi, USB tethering and mobile broadband.
    const HARDWARE: [&str; 4] = ["en", "eth", "wl", "ww"];

    pub struct Interfaces(Networks);

    impl Interfaces {
        pub fn new() -> io::Result<Self> {
            Networks::new().map(Self).map_err(io::Error::other)
        }

        pub fn read(&mut self) -> io::Result<Vec<Interface>> {
            self.0.refresh(true);
            let interfaces = self.0.iter().map(|(name, data)| {
                let name = name.to_string_lossy().into_owned();
                Interface {
                    hardware: HARDWARE.iter().any(|prefix| name.starts_with(prefix)),
                    bytes: [data.total_received(), data.total_transmitted()],
                    name,
                }
            });
            Ok(interfaces.filter(|i| !i.name.starts_with("lo")).collect())
        }
    }
}

#[cfg(windows)]
mod source {
    use std::io;
    use std::ptr::null_mut;

    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2Ex, IF_TYPE_SOFTWARE_LOOPBACK, MibIfTableNormal,
    };

    use super::Interface;

    // Bits of `InterfaceAndOperStatusFlags` (netioapi.h).
    const HARDWARE: u8 = 1;
    /// A driver layer that repeats its adapter's counters.
    const FILTER: u8 = 1 << 1;

    pub struct Interfaces;

    impl Interfaces {
        pub fn new() -> io::Result<Self> {
            Ok(Self)
        }

        pub fn read(&mut self) -> io::Result<Vec<Interface>> {
            let mut table = null_mut();
            // SAFETY: on success the table holds `NumEntries` rows until `FreeMibTable`.
            unsafe {
                let status = GetIfTable2Ex(MibIfTableNormal, &mut table);
                if status != 0 {
                    return Err(io::Error::from_raw_os_error(status as i32));
                }
                let first = (&raw const (*table).Table).cast();
                let rows: &[windows_sys::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2] =
                    std::slice::from_raw_parts(first, (*table).NumEntries as usize);
                let interfaces = rows
                    .iter()
                    .filter(|row| {
                        row.InterfaceAndOperStatusFlags._bitfield & FILTER == 0
                            && row.Type != IF_TYPE_SOFTWARE_LOOPBACK
                    })
                    .map(|row| Interface {
                        name: row.InterfaceLuid.Value.to_string(),
                        hardware: row.InterfaceAndOperStatusFlags._bitfield & HARDWARE != 0,
                        bytes: [row.InOctets, row.OutOctets],
                    })
                    .collect();
                FreeMibTable(table.cast());
                Ok(interfaces)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interface(name: &str, hardware: bool) -> Interface {
        Interface {
            name: name.into(),
            hardware,
            bytes: [0; 2],
        }
    }

    fn names(interfaces: Vec<Interface>) -> Vec<String> {
        counted(interfaces).into_iter().map(|i| i.name).collect()
    }

    #[test]
    fn a_vpn_is_not_counted_beside_its_adapter() {
        let both = vec![interface("en0", true), interface("utun3", false)];
        assert_eq!(names(both), ["en0"]);
        assert_eq!(names(vec![interface("vnic", false)]), ["vnic"]);
    }

    #[test]
    fn this_machine_has_an_interface_to_read() {
        let mut meter = NetworkMeter::new().unwrap();
        let start = Instant::now();
        assert_eq!(meter.read(start).unwrap(), None);
        let later = start + std::time::Duration::from_secs(1);
        assert!(meter.read(later).unwrap().is_some_and(|t| t.down >= 0.0));
    }
}
