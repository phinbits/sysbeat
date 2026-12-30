//! Running a tool: with a deadline, a limit on how much it may say, and in a folder with nothing of
//! a project in it. It stays in this process's group and job, so the app stops it with this process.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};

use crate::tools;

/// Longer than any tool here takes, and shorter than the app keeps a meter nothing needs. So a run
/// can end, and is remembered, when nothing needs its meter any more.
const DEADLINE: Duration = Duration::from_secs(25);
const MOST: u64 = 256 * 1024;
/// How long output may still follow the end of the program that wrote it.
const TRAILING: Duration = Duration::from_millis(200);

/// A command for `program`, ready for arguments.
pub fn command(program: &Path) -> io::Result<Command> {
    let folder = std::env::temp_dir().join("sysbeat-usage");
    std::fs::create_dir_all(&folder)?;
    let mut command = Command::new(program);
    command
        .current_dir(folder)
        .env("PATH", tools::path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    crate::process::hide_window(&mut command);
    Ok(command)
}

/// Has the tool use the account in `folder`, if it is for another one than the usual. The tool
/// finds that folder in `variable`.
pub fn use_account(
    command: &mut Command,
    variable: &str,
    folder: Option<&str>,
) -> Result<(), String> {
    if let Some(folder) = folder {
        // Against this folder, as the tool runs in another.
        let folder = std::path::absolute(tools::home_path(folder));
        command.env(variable, folder.map_err(|_| "Bad account folder")?);
    }
    Ok(())
}

/// A running tool.
pub struct Session {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
    deadline: Instant,
}

/// Why there is no further line.
#[derive(Debug, PartialEq)]
pub struct TimedOut;

impl Session {
    pub fn start(mut command: Command) -> io::Result<Self> {
        let mut child = command.spawn()?;
        let input = child.stdin.take();
        let output = child.stdout.take();
        let (send, lines) = sync_channel(64);
        std::thread::spawn(move || {
            let Some(output) = output else { return };
            let mut output = BufReader::new(output.take(MOST));
            let mut line = Vec::new();
            while output.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                if send
                    .send(String::from_utf8_lossy(&line).into_owned())
                    .is_err()
                {
                    return;
                }
                line.clear();
            }
        });
        Ok(Self {
            child,
            input,
            lines,
            deadline: Instant::now() + DEADLINE,
        })
    }

    pub fn send(&mut self, line: &str) -> io::Result<()> {
        let input = self.input.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        writeln!(input, "{line}")?;
        input.flush()
    }

    pub fn close_input(&mut self) {
        self.input = None;
    }

    /// `None` once it has ended.
    pub fn line(&mut self) -> Result<Option<String>, TimedOut> {
        loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(TimedOut);
            }
            match self.lines.recv_timeout(left.min(TRAILING)) {
                Ok(line) => return Ok(Some(line)),
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
                // Something it started may keep the pipe open after it ended.
                Err(RecvTimeoutError::Timeout) => {
                    if matches!(self.child.try_wait(), Ok(Some(_))) {
                        return Ok(self.lines.try_recv().ok());
                    }
                }
            }
        }
    }

    /// All it says until it ends.
    pub fn rest(&mut self) -> Result<String, TimedOut> {
        let mut all = String::new();
        while let Some(line) = self.line()? {
            all.push_str(&line);
        }
        Ok(all)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Both fail only when it has ended already.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn shell(script: &str) -> Session {
        let mut command = command(Path::new("/bin/sh")).unwrap();
        command.args(["-c", script]).stdin(Stdio::piped());
        Session::start(command).unwrap()
    }

    #[test]
    fn a_tool_is_read_to_its_end() {
        let mut session = shell("read a; echo \"got $a\"; sleep 1000 & echo done");
        session.send("x").unwrap();
        session.close_input();
        assert_eq!(session.rest().unwrap(), "got x\ndone\n");
    }

    #[test]
    fn a_tool_that_hangs_is_given_up() {
        let mut session = shell("sleep 1000");
        session.deadline = Instant::now();
        assert_eq!(session.line(), Err(TimedOut));
    }
}
