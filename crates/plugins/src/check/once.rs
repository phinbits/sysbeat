//! One run of a command, the way the app starts it, until its first line.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::manifest::Manifest;
use crate::process::Process;
use crate::recent::Variables;
use crate::runner::{LONGEST_LINE, command};
use crate::text::shown;

/// For a command to end by itself after its line, so that all it says on standard error is there.
const GRACE: Duration = Duration::from_secs(1);
/// Of standard error: the end of it is kept, where the reason usually is.
const ERROR_BYTES: usize = 4096;
const ERROR_LINES: usize = 20;
const ERROR_LINE: usize = 200;

pub struct Ran {
    /// The first line, or why there is none.
    pub line: Result<String, String>,
    /// What it wrote to standard error, as it may be shown.
    pub errors: Vec<String>,
}

/// Runs it, and stops it with all it started.
pub fn run(manifest: &Manifest, variables: &Variables, fed: (Option<String>, Duration)) -> Ran {
    start(manifest, variables, fed).unwrap_or_else(|error| Ran {
        line: Err(error.to_string()),
        errors: Vec::new(),
    })
}

fn start(
    manifest: &Manifest,
    variables: &Variables,
    (input, patience): (Option<String>, Duration),
) -> io::Result<Ran> {
    let mut command = command(manifest, variables)?;
    command.stderr(Stdio::piped());
    let mut process = Process::start_watched(&mut command)?;
    // Kept open to the end, as the app does. A command need not read it.
    let mut stdin = process.input();
    if let (Some(stdin), Some(input)) = (&mut stdin, input) {
        let _ = stdin.write_all(input.as_bytes());
    }
    let lines = first_line(process.output());
    let (errors, errors_read) = tail(process.errors());
    let deadline = Instant::now() + patience;
    let none = || format!("no line within {} seconds", patience.as_secs());
    let line = match lines.recv_timeout(patience) {
        Ok(Ok(Some(line))) => {
            wait(&mut process, Instant::now() + GRACE);
            Ok(line)
        }
        Ok(Ok(None)) => Err(wait(&mut process, deadline)
            .map_or_else(none, |status| format!("said nothing, {status}"))),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err(none()),
    };
    process.stop();
    wait(&mut process, Instant::now() + GRACE);
    // Not for good: what left the process group may still hold the pipe.
    let _ = errors_read.recv_timeout(GRACE);
    let errors = errors.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(Ran {
        line,
        errors: visible(&errors),
    })
}

/// `None` if it has not ended by `until`.
fn wait(process: &mut Process, until: Instant) -> Option<ExitStatus> {
    loop {
        match process.end() {
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            status => return status.ok().flatten(),
        }
    }
}

/// Sends the first line that says something, and reads on, so that the command can go on talking.
fn first_line(output: Option<impl Read + Send + 'static>) -> Receiver<io::Result<Option<String>>> {
    let (send, lines) = channel();
    std::thread::spawn(move || {
        let Some(output) = output else { return };
        let mut output = BufReader::new(output);
        // Nobody is there to tell once the check is over.
        let _ = send.send(next_line(&mut output));
        let _ = io::copy(&mut output, &mut io::sink());
    });
    lines
}

fn next_line(output: &mut impl BufRead) -> io::Result<Option<String>> {
    loop {
        let mut line = Vec::new();
        let length = (&mut *output)
            .take(LONGEST_LINE)
            .read_until(b'\n', &mut line)?;
        if length as u64 == LONGEST_LINE {
            return Err(io::Error::other("its line is too long"));
        }
        if length == 0 {
            return Ok(None);
        }
        let line = String::from_utf8_lossy(&line);
        if !line.trim().is_empty() {
            return Ok(Some(line.into_owned()));
        }
    }
}

/// Gathers the last bytes of `errors`. The channel closes at its end.
fn tail(errors: Option<impl Read + Send + 'static>) -> (Arc<Mutex<Vec<u8>>>, Receiver<()>) {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let (done, read) = channel();
    let own = kept.clone();
    std::thread::spawn(move || {
        let _done = done;
        let Some(mut errors) = errors else { return };
        let mut chunk = [0; 1024];
        while let Ok(length @ 1..) = errors.read(&mut chunk) {
            let mut own = own.lock().unwrap_or_else(PoisonError::into_inner);
            own.extend_from_slice(&chunk[..length]);
            let over = own.len().saturating_sub(ERROR_BYTES);
            own.drain(..over);
        }
    });
    (kept, read)
}

fn visible(errors: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(errors);
    let lines = text.lines().map(|line| shown(line, ERROR_LINE));
    let lines: Vec<String> = lines.filter(|line| !line.is_empty()).collect();
    lines[lines.len().saturating_sub(ERROR_LINES)..].to_vec()
}
