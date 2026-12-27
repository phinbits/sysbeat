use std::io;
use std::net::IpAddr;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Answers with the caller's address and nothing else. Run by AWS.
const SERVICE: &str = "https://checkip.amazonaws.com";
const FRESH: Duration = Duration::from_secs(120);
const RETRY: Duration = Duration::from_secs(15);

/// The address the internet sees. Asking sends a request to an outside service, so only while the
/// network panel is open, and again only when the answer is old or this machine changed networks.
#[derive(Default)]
pub struct PublicAddress {
    answer: Arc<Mutex<Option<IpAddr>>>,
    asked: Option<(IpAddr, Instant)>,
}

impl PublicAddress {
    /// The last answer. A new one arrives in the background. `local` tells networks apart.
    pub fn get(&mut self, local: Option<IpAddr>, now: Instant) -> Option<IpAddr> {
        let Some(local) = local else {
            // Offline. What comes next may be another network that gives out the same address.
            *self = Self::default();
            return None;
        };
        let answer = *self.answer.lock().unwrap_or_else(PoisonError::into_inner);
        let same_network = self.asked.is_some_and(|(from, _)| from == local);
        let lasts = if answer.is_some() { FRESH } else { RETRY };
        let recent = self.asked.is_some_and(|(_, at)| now - at < lasts);
        if same_network && recent {
            return answer;
        }
        self.asked = Some((local, now));
        if !same_network {
            // A late answer about the previous network goes to the old cell.
            self.answer = Arc::default();
        }
        let cell = self.answer.clone();
        std::thread::spawn(move || {
            let answer = ask()
                .inspect_err(|error| eprintln!("sysbeat: public address: {error}"))
                .ok();
            *cell.lock().unwrap_or_else(PoisonError::into_inner) = answer;
        });
        answer.filter(|_| same_network)
    }
}

/// With the system's curl, which macOS and Windows both have: an HTTPS library would be the
/// largest dependency here, for one request.
fn ask() -> io::Result<IpAddr> {
    let mut curl = curl();
    let output = curl
        .args([
            "-q",
            "-fsS",
            "--proto",
            "=https",
            "--max-time",
            "10",
            "--max-filesize",
            "1000",
            SERVICE,
        ])
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(reason.trim().to_owned()));
    }
    parse(&output.stdout).ok_or_else(|| io::Error::other("the answer is not an address"))
}

fn parse(answer: &[u8]) -> Option<IpAddr> {
    std::str::from_utf8(answer).ok()?.trim().parse().ok()
}

#[cfg(not(windows))]
fn curl() -> Command {
    Command::new("/usr/bin/curl")
}

#[cfg(windows)]
fn curl() -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let windir = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
    let mut curl = Command::new(std::path::Path::new(&windir).join(r"System32\curl.exe"));
    curl.creation_flags(CREATE_NO_WINDOW);
    curl
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_address_is_an_answer() {
        assert_eq!(parse(b"203.0.113.7\n"), Some([203, 0, 113, 7].into()));
        assert_eq!(parse(b"<html>Sign in to Wi-Fi</html>"), None);
        assert_eq!(parse(b""), None);
    }

    #[test]
    fn a_fresh_answer_is_kept_until_the_network_changes() {
        let [home, public]: [IpAddr; 2] = [[10, 0, 0, 2].into(), [203, 0, 113, 7].into()];
        let now = Instant::now();
        let mut address = PublicAddress {
            answer: Arc::new(Mutex::new(Some(public))),
            asked: Some((home, now)),
        };
        assert_eq!(address.get(Some(home), now + FRESH / 2), Some(public));
        assert_eq!(address.asked, Some((home, now)));
        assert_eq!(address.get(None, now), None);
        assert_eq!(address.asked, None, "the next network is asked about");
    }
}
