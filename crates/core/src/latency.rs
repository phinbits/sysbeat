use std::io;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Cloudflare's public DNS server, which answers from a data centre nearby.
const SERVER: SocketAddr = SocketAddr::new(IpAddr::V4(std::net::Ipv4Addr::new(1, 1, 1, 1)), 443);
const EVERY: Duration = Duration::from_secs(3);
/// Below `EVERY`, so one measurement ends before the next starts.
const TIMEOUT: Duration = Duration::from_secs(2);
/// An older answer says little about now.
const STALE: Duration = Duration::from_secs(15);

/// How long the internet takes to answer. Each measurement opens and closes one connection to an
/// outside server, so only while the network panel is open.
#[derive(Default)]
pub struct Latency {
    answer: Arc<Mutex<Option<Duration>>>,
    asked: Option<(IpAddr, Instant)>,
}

impl Latency {
    /// The last measurement, `None` when it failed. A new one arrives in the background. `local`
    /// tells networks apart.
    pub fn get(&mut self, local: Option<IpAddr>, now: Instant) -> Option<Duration> {
        let local = local?;
        let age = match self.asked {
            Some((from, at)) if from == local => now - at,
            _ => STALE,
        };
        if age >= STALE {
            // A late answer about the previous network goes to the old cell.
            self.answer = Arc::default();
        }
        if age >= EVERY {
            self.asked = Some((local, now));
            let cell = self.answer.clone();
            std::thread::spawn(move || {
                let answer = measure(SERVER)
                    .inspect_err(|error| eprintln!("sysbeat: latency: {error}"))
                    .ok();
                *cell.lock().unwrap_or_else(PoisonError::into_inner) = answer;
            });
        }
        *self.answer.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One round trip: opening a connection waits for the server's first answer. Unlike a ping, it
/// needs no special rights.
fn measure(server: SocketAddr) -> io::Result<Duration> {
    let start = Instant::now();
    TcpStream::connect_timeout(&server, TIMEOUT)?;
    Ok(start.elapsed())
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn a_server_that_answers_has_a_latency() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = listener.local_addr().unwrap();
        assert!(measure(server).unwrap() < TIMEOUT);
        drop(listener);
        assert!(measure(server).is_err());
    }

    #[test]
    fn an_answer_is_kept_until_it_is_stale_or_the_network_changes() {
        let now = Instant::now();
        let home = IpAddr::from([192, 168, 1, 2]);
        let answer = Some(Duration::from_millis(20));
        let latency = || Latency {
            answer: Arc::new(Mutex::new(answer)),
            asked: Some((home, now)),
        };
        assert_eq!(latency().get(Some(home), now + EVERY / 2), answer);
        assert_eq!(latency().get(None, now), None);
    }
}
