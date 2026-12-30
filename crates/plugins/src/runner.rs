use std::io::{self, BufRead, BufReader, Read};
use std::process::{ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use sysbeat_core::{Ask, Details, Meter, Picked, Reading, Used};

use crate::manifest::Manifest;
use crate::output::Output;
use crate::process::Process;
use crate::recent::{self, News, Variables};
use crate::{declared, tools, uses};

mod input;
mod schedule;

/// Longer than any sensible line.
pub(crate) const LONGEST_LINE: u64 = 64 * 1024;
/// How many intervals may pass without a line before the command counts as stuck.
const PATIENCE: u32 = 3;
/// For a slow start on top of that.
const SLACK: Duration = Duration::from_secs(5);
/// Between two lines, so that a command that never stops talking can't keep this app busy.
const BREATH: Duration = Duration::from_millis(50);

/// A plugin's command: run again an interval after it ends, and stopped when this is dropped. A new
/// one for the same command keeps to that interval too. Nothing runs before it is configured, and no
/// new run starts while it rests.
pub struct Runner {
    pub(crate) shared: Arc<Shared>,
    manifest: Manifest,
    patience: Duration,
    /// The command starts only once it has something to read.
    wants_input: bool,
    /// The last line, parsed.
    output: Output,
}

pub(crate) struct Shared {
    state: Mutex<State>,
    /// Signalled when a run may be due, or has to end.
    stop: Condvar,
    /// Signalled when there is something else for a command's input, or a run ended.
    fed: Condvar,
}

struct State {
    /// The newest line for the command's input, if it uses other modules.
    input: Option<String>,
    /// Whether the run said something since it got something new.
    answered: bool,
    /// Counts the runs that ended.
    ended: u64,
    /// What it said last, if that wasn't looked at yet. Only the newest line is worth parsing.
    news: Option<News>,
    /// The same of the current run, or else of the one before. It is remembered when that ends.
    last: Option<News>,
    heard_at: Instant,
    /// The process, while it runs.
    child: Option<Process>,
    stopped: bool,
    /// Nothing needs the module now. A run that is going may end, but none starts.
    resting: bool,
    /// The variables of the chosen options. `None` until they are known.
    options: Option<Variables>,
    /// The chosen interval.
    every: Duration,
    /// Of the last run that ended.
    ended_at: Option<SystemTime>,
    /// They changed since the last run started.
    changed: bool,
    /// Of the last run.
    ran_at: Option<SystemTime>,
    /// Not an `Instant`, which stands still while the computer sleeps.
    due: SystemTime,
}

impl Runner {
    pub fn start(manifest: &Manifest) -> Self {
        let state = State {
            input: None,
            answered: false,
            ended: 0,
            news: None,
            last: None,
            heard_at: Instant::now(),
            child: None,
            stopped: false,
            resting: false,
            options: None,
            every: manifest.interval,
            ended_at: None,
            changed: false,
            ran_at: None,
            due: SystemTime::now(),
        };
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            stop: Condvar::new(),
            fed: Condvar::new(),
        });
        let (worker, own) = (shared.clone(), manifest.clone());
        std::thread::spawn(move || worker.run(&own));
        Self {
            shared,
            manifest: manifest.clone(),
            patience: manifest.interval * PATIENCE + SLACK,
            wants_input: !manifest.uses.is_empty(),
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
        if std::mem::take(&mut state.resting) {
            // No run was started meanwhile, so none is late.
            if state.child.is_none() {
                state.heard_at = ask.now;
            }
            self.shared.stop.notify_all();
        }
        if self.wants_input && state.input.is_none() {
            state.heard_at = ask.now;
        }
        match state.news.take() {
            Some(news) => {
                let output = news.and_then(|line| Output::parse(&line, &self.manifest.bars));
                self.output = output.unwrap_or_else(|why| Output::failed(&why));
            }
            None if state.owes_a_line()
                && ask.now.saturating_duration_since(state.heard_at) > self.patience =>
            {
                self.output = Output::failed("No answer");
                // The thread then starts it anew.
                state.kill();
                state.heard_at = ask.now;
            }
            None => {}
        }
        Ok(self.output.reading.clone())
    }

    fn configure(&mut self, picked: Picked, every: Option<Duration>) {
        // Never more often than the plugin allows.
        let shortest = self.manifest.shortest();
        let every = every.map_or(self.manifest.interval, |every| every.max(shortest));
        self.patience = every * PATIENCE + SLACK;
        self.shared.configure(&self.manifest, (picked, every));
    }

    fn hand(&mut self, used: &[Used]) {
        if !self.wants_input {
            return;
        }
        let line = uses::line(used);
        let mut state = self.shared.lock();
        if state.input.as_ref() == Some(&line) {
            return;
        }
        if state.answered || state.input.is_none() {
            state.heard_at = Instant::now();
            state.answered = false;
        }
        state.input = Some(line);
        self.shared.fed.notify_all();
        self.shared.stop.notify_all();
    }

    fn rest(&mut self) {
        self.shared.lock().resting = true;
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
        self.shared.fed.notify_all();
    }
}

impl State {
    fn spawn(
        &mut self,
        manifest: &Manifest,
        options: &Variables,
    ) -> io::Result<(Option<ChildStdout>, Option<ChildStdin>)> {
        let mut child = Process::start(&mut command(manifest, options)?)?;
        let pipes = (child.output(), child.input());
        self.answered = false;
        self.child = Some(child);
        Ok(pipes)
    }

    /// A command that answered what it was given may wait for something new, however long.
    fn owes_a_line(&self) -> bool {
        self.input.is_none() || !self.answered || self.child.is_none()
    }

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

    fn run(self: Arc<Self>, manifest: &Manifest) {
        while let Some(state) = self.await_due(manifest) {
            let (options, run) = self.run_once(manifest, state);
            if let Err(error) = run {
                self.tell(manifest, Err(error.to_string()));
            }
            self.end_input();
            self.remember(manifest, &options);
            self.schedule_next(manifest);
        }
    }

    /// Not of a run that was cut short: what it said may not be all.
    fn remember(&self, manifest: &Manifest, options: &Variables) {
        let state = self.lock();
        let whole = !state.stopped && !state.is_stale(manifest);
        if let Some(last) = state.last.clone().filter(|_| whole) {
            recent::remember(manifest, options, last);
        }
    }

    /// Runs the command until it ends, however long that takes. Also returns the variables it got.
    /// The `state` is still the one in which it was due.
    fn run_once(
        self: &Arc<Self>,
        manifest: &Manifest,
        mut state: MutexGuard<State>,
    ) -> (Variables, io::Result<()>) {
        let options = state.options.clone().unwrap_or_default();
        state.last = None;
        state.changed = false;
        state.ran_at = Some(SystemTime::now());
        let output = state.spawn(manifest, &options).map(|(output, input)| {
            if let Some(input) = input {
                self.clone().feed(input, state.ended);
            }
            output
        });
        drop(state);
        let run = output.and_then(|output| self.follow(manifest, output));
        (options, run)
    }

    fn follow(&self, manifest: &Manifest, output: Option<ChildStdout>) -> io::Result<()> {
        let read = output.map_or(Ok(false), |output| self.listen(manifest, output));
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
    fn listen(&self, manifest: &Manifest, output: impl Read) -> io::Result<bool> {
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
                self.tell(manifest, Ok(line.into_owned()));
                let state = self.lock();
                drop(self.stop.wait_timeout_while(state, BREATH, |s| !s.stopped));
            }
        }
    }

    fn tell(&self, manifest: &Manifest, news: News) {
        let mut state = self.lock();
        if state.is_stale(manifest) {
            return;
        }
        state.answered = true;
        state.last = Some(news.clone());
        state.news = Some(news);
        state.heard_at = Instant::now();
    }
}

pub(crate) fn command(manifest: &Manifest, options: &Variables) -> io::Result<Command> {
    let program = &manifest.command[0];
    // A path starts from the plugin's folder. Anything else is looked up in the `PATH`.
    let mut command = if program == tools::SELF {
        Command::new(std::env::current_exe()?)
    } else if program.contains(['/', '\\']) {
        Command::new(manifest.folder.join(program))
    } else {
        Command::new(program)
    };
    // Only what is declared and chosen here.
    let inherited = std::env::vars_os().map(|(name, _)| name);
    for name in inherited.filter(|n| n.to_string_lossy().starts_with(declared::VARIABLE)) {
        command.env_remove(name);
    }
    command
        .envs(options.iter().map(|(name, value)| (name, value)))
        .args(&manifest.command[1..])
        .env("PATH", tools::path())
        .current_dir(&manifest.folder)
        .stdin(if manifest.uses.is_empty() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped());
    Ok(command)
}
