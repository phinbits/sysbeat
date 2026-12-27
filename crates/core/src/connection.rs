use std::net::IpAddr;

use sysinfo::Networks;

/// The name of the connection to the internet, such as "Wi-Fi (en0)". Looked up again only when
/// this machine's address changes.
#[derive(Default)]
pub struct Connection {
    known: Option<(IpAddr, String)>,
}

impl Connection {
    pub fn name(&mut self, local: Option<IpAddr>) -> Option<String> {
        let local = local?;
        if let Some((_, name)) = self.known.as_ref().filter(|(from, _)| *from == local) {
            return Some(name.clone());
        }
        let name = name(interface(local)?);
        self.known = Some((local, name.clone()));
        Some(name)
    }
}

/// The interface with this address.
fn interface(address: IpAddr) -> Option<String> {
    let networks = Networks::new_with_refreshed_list()
        .inspect_err(|error| eprintln!("sysbeat: connection: {error}"))
        .ok()?;
    let mut interfaces = networks.iter();
    let (name, _) =
        interfaces.find(|(_, data)| data.ip_networks().iter().any(|ip| ip.addr == address))?;
    Some(name.to_string_lossy().into_owned())
}

/// Windows names its connections for people already.
#[cfg(not(target_os = "macos"))]
fn name(interface: String) -> String {
    interface
}

#[cfg(target_os = "macos")]
fn name(interface: String) -> String {
    use std::process::{Command, Stdio};

    let ports = Command::new("/usr/sbin/networksetup")
        .arg("-listallhardwareports")
        .stdin(Stdio::null())
        .output()
        .inspect_err(|error| eprintln!("sysbeat: networksetup: {error}"));
    let ports = ports.map(|o| o.stdout).unwrap_or_default();
    named(interface, &String::from_utf8_lossy(&ports))
}

/// `ports` has a "Hardware Port: Wi-Fi" line above each "Device: en0" line.
#[cfg(any(target_os = "macos", test))]
fn named(interface: String, ports: &str) -> String {
    const VPN: [&str; 3] = ["utun", "ppp", "ipsec"];
    let mut port = None;
    for line in ports.lines() {
        if let Some(name) = line.strip_prefix("Hardware Port: ") {
            port = Some(name);
        } else if line.strip_prefix("Device: ") == Some(&interface) {
            break;
        } else if line.is_empty() {
            port = None;
        }
    }
    match port {
        // Some adapters' names have it already.
        Some(port) if port.contains(&interface) => port.to_owned(),
        Some(port) => format!("{port} ({interface})"),
        None if VPN.iter().any(|v| interface.starts_with(v)) => format!("VPN ({interface})"),
        None => interface,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_leads_to_its_interface() {
        if cfg!(windows) {
            // The list leaves out the loopback there. Offline, there is no other address to try.
            let address = crate::network::local_address();
            assert!(
                address.is_none_or(|a| interface(a).is_some()),
                "{address:?}"
            );
        } else {
            let name = interface(IpAddr::from([127, 0, 0, 1])).unwrap();
            assert!(name.starts_with("lo"), "{name}");
        }
    }

    #[test]
    fn an_interface_goes_by_its_port() {
        let ports = "
Hardware Port: Ethernet Adapter (en3)
Device: en3
Ethernet Address: 00:00:00:00:00:00

Hardware Port: Wi-Fi
Device: en0
Ethernet Address: 00:00:00:00:00:00

VLAN Configurations
===================
";
        let name = |interface: &str| named(interface.to_owned(), ports);
        assert_eq!(name("en0"), "Wi-Fi (en0)");
        assert_eq!(name("en3"), "Ethernet Adapter (en3)");
        assert_eq!(name("utun4"), "VPN (utun4)");
        assert_eq!(name("bridge9"), "bridge9");
    }
}
