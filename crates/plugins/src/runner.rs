use std::io::{self, BufRead, BufReader, Read};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sysbeat_core::{Ask, Details, Meter, Reading};

use crate::manifest::Manifest;
use crate::output::Output;
use crate::process::Process;

/// Longer than any sensible line.
const LONGEST_LINE: u64 = 64 * 1024;
/// How many intervals may pass without a line before the command counts as stuck.
const PATIENCE: u32 = 3;
/// For a slow start on top of that.
const SLACK: Duration = Duration::from_secs(5);
/// Between two lines, so that a command that never stops talking can't keep this app busy.
const BREATH: Duration = Duration::from_millis(50);

/// A plugin's command: run again an interval after it ends, and stopped when this is dropped.
pub struct Runner {
    shared: Arc<Shared>,
    patience: Duration,
    /// The last line, parsed.
    output: Output,
}

struct Shared {
    state: Mutex<State>,
    stop: Condvar,
}

struct State {
    /// What it said last, if that wasn't looked at yet. Only the newest line is worth parsing.
    news: Option<Result<String, String>>,
    heard_at: Instant,
    /// The process, while it runs.
    child: Option<Process>,
    stopped: bool,
}

impl Runner {
    pub fn start(manifest: &Manifest) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                news: None,
                heard_at: Instant::now(),
                child: None,
                stopped: false,
            }),
            stop: Condvar::new(),
        });
        let (worker, manifest) = (shared.clone(), manifest.clone());
        let patience = manifest.interval * PATIENCE + SLACK;
        std::thread::spawn(move || worker.run(&manifest));
        Self {
            shared,
            patience,
            output: Output {
                reading: Reading {
                    pending: true,
                    ..Reading::default()
                },
                lines: Vec::new(),
            },
        }
    }
}

impl Meter for Runner {
    fn read(&mut self, ask: Ask) -> io::Result<Reading> {
        let mut state = self.shared.lock();
        match state.news.take() {
            Some(news) => {
                let output = news.and_then(|line| Output::parse(&line));
                self.output = output.unwrap_or_else(|why| Output::failed(&why));
            }
            None if ask.now.saturating_duration_since(state.heard_at) > self.patience => {
                self.output = Output::failed("No answer");
                // The thread then starts it anew.
                state.kill();
                state.heard_at = ask.now;
            }
            None => {}
        }
        Ok(self.output.reading.clone())
    }

    fn details(&mut self, _: Ask) -> Details {
        Details {
            lines: self.output.lines.clone(),
            pending: false,
        }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.stopped = true;
        state.kill();
        self.shared.stop.notify_all();
    }
}

impl State {
    /// The thread still collects the process.
    fn kill(&mut self) {
        if let Some(child) = &mut self.child {
            child.stop();
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn run(&self, manifest: &Manifest) {
        loop {
            if let Err(error) = self.run_once(manifest) {
                self.tell(Err(error.to_string()));
            }
            let waiting = |state: &mut State| !state.stopped;
            let state = self.lock();
            let waited = self
                .stop
                .wait_timeout_while(state, manifest.interval, waiting);
            if waited.unwrap_or_else(PoisonError::into_inner).0.stopped {
                return;
            }
        }
    }

    /// Runs the command until it ends, however long that takes.
    fn run_once(&self, manifest: &Manifest) -> io::Result<()> {
        let output = {
            let mut state = self.lock();
            if state.stopped {
                return Ok(());
            }
            let mut child = Process::start(&mut command(manifest))?;
            let output = child.output();
            state.child = Some(child);
            output
        };
        let read = output.map_or(Ok(false), |output| self.listen(output));
        if read.is_err() {
            self.lock().kill();
        }
        let status = self.collect()?;
        match (read?, status) {
            (false, Some(status)) => Err(io::Error::other(format!("said nothing, {status}"))),
            _ => Ok(()),
        }
    }

    /// Waits for the process, which may outlive its output, in a way that lets others stop it.
    fn collect(&self) -> io::Result<Option<ExitStatus>> {
        const LONGEST: Duration = Duration::from_secs(1);
        let mut pause = Duration::from_millis(5);
        let mut state = self.lock();
        while let Some(child) = &mut state.child {
            if let Some(status) = child.end()? {
                state.child = None;
                return Ok(Some(status));
            }
            let waited = self.stop.wait_timeout(state, pause);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
            pause = (pause * 2).min(LONGEST);
        }
        Ok(None)
    }

    /// Passes on every line. Returns whether there was any.
    fn listen(&self, output: impl Read) -> io::Result<bool> {
        let mut output = BufReader::new(output);
        let mut heard = false;
        loop {
            let mut line = Vec::new();
            let length = (&mut output)
                .take(LONGEST_LINE)
                .read_until(b'\n', &mut line)?;
            if length as u64 == LONGEST_LINE {
                return Err(io::Error::other("its line is too long"));
            }
            if length == 0 {
                return Ok(heard);
            }
            let line = String::from_utf8_lossy(&line);
            if !line.trim().is_empty() {
                heard = true;
                self.tell(Ok(line.into_owned()));
                let state = self.lock();
                drop(self.stop.wait_timeout_while(state, BREATH, |s| !s.stopped));
            }
        }
    }

    fn tell(&self, news: Result<String, String>) {
        let mut state = self.lock();
        state.news = Some(news);
        state.heard_at = Instant::now();
    }
}

fn command(manifest: &Manifest) -> Command {
    let program = &manifest.command[0];
    // A path starts from the plugin's folder. Anything else is looked up in this app's own PATH.
    let mut command = if program.contains(['/', '\\']) {
        Command::new(manifest.folder.join(program))
    } else {
        Command::new(program)
    };
    command
        .args(&manifest.command[1..])
        .current_dir(&manifest.folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    command
}
