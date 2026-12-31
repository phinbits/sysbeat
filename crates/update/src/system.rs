//! What installing is on each system: what gets replaced, what takes its place, and how it starts.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod windows;

use std::io::{self, Read};
use std::path::Path;
#[cfg(any(not(target_os = "macos"), test))]
use std::process::Child;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sysbeat_plugins::Process;

#[cfg(target_os = "macos")]
pub(crate) use macos::{detach_left, exchange, prepare, start, target};
#[cfg(not(target_os = "macos"))]
pub(crate) use windows::{detach_left, exchange, prepare, start, target};

use crate::work::{WORK, clear, lock};

/// The argument of a newly installed app, followed by the process id of the one it replaced.
pub const UPDATED: &str = "updated";
/// The argument that has the app print its version and end, before it opens or reads anything.
pub const PRINT_VERSION: &str = "version";
/// For the old app to end.
const LONGEST_WAIT: Duration = Duration::from_secs(30);
/// For each of the system's tools, long enough for a slow disk.
#[cfg(target_os = "macos")]
const DEADLINE: Duration = Duration::from_secs(300);
/// For a new app to say its version.
const ANSWER_TIME: Duration = Duration::from_secs(60);

/// Removes what an update left beside the app, the old one too.
pub fn tidy() {
    if let Some(app) = target() {
        tidy_at(&app);
    }
}

/// Leaves an install that is running alone.
pub(crate) fn tidy_at(app: &Path) {
    let (Some(folder), Some(_lock)) = (app.parent(), lock(app)) else {
        return;
    };
    if let Err(error) = clear(&folder.join(WORK)) {
        eprintln!("sysbeat: update: {error}");
    }
}

/// Waits for the process to end, as only one copy of the app can run.
pub fn wait_for(process: u32) {
    let deadline = Instant::now() + LONGEST_WAIT;
    while runs(process) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
fn runs(process: u32) -> bool {
    let Ok(id) = libc::pid_t::try_from(process) else {
        return false;
    };
    // SAFETY: signal 0 sends nothing, it only says whether there is such a process.
    id > 0 && unsafe { libc::kill(id, 0) } == 0
}

#[cfg(windows)]
fn runs(process: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: the handle is checked, waited on for no time and closed here.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, process);
        if handle.is_null() {
            return false;
        }
        let runs = WaitForSingleObject(handle, 0) == WAIT_TIMEOUT;
        CloseHandle(handle);
        runs
    }
}

/// Runs a new app before it takes the old one's place, which it only does if this one starts.
pub(crate) fn answers(program: &Path, version: &str) -> Result<(), String> {
    let mut command = Command::new(program);
    let said = run_within(command.arg(PRINT_VERSION), ANSWER_TIME)?;
    if said.trim() != version {
        return Err(format!("The new app doesn't say that it is {version}"));
    }
    Ok(())
}

/// Whether `child` still runs after `time`. One that can't load or crashes at once doesn't.
#[cfg(any(not(target_os = "macos"), test))]
pub(crate) fn stays(child: &mut Child, time: Duration) -> io::Result<bool> {
    std::thread::sleep(time);
    Ok(child.try_wait()?.is_none())
}

/// What it printed, if it did well and in time.
#[cfg(target_os = "macos")]
pub(crate) fn run(command: &mut Command) -> Result<String, String> {
    run_within(command, DEADLINE)
}

/// Whatever the command started is stopped with it.
pub(crate) fn run_within(command: &mut Command, time: Duration) -> Result<String, String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let failed = |error: io::Error| format!("{name}: {error}");
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut process = Process::start(command).map_err(failed)?;
    let printed = read_aside(process.output());
    let said = read_aside(process.errors());
    let deadline = Instant::now() + time;
    let mut late = false;
    let status = loop {
        if let Some(status) = process.end().map_err(failed)? {
            break status;
        }
        if !late && Instant::now() >= deadline {
            late = true;
            process.stop();
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if late {
        return Err(format!("{name} took too long"));
    }
    let [printed, said] = [printed, said].map(|reader| reader.join().unwrap_or_default());
    if !status.success() {
        return Err(format!("{name}: {}", said.trim()));
    }
    Ok(printed)
}

/// Reads as it comes, so that a full pipe never stops the program.
fn read_aside(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe
            && let Err(error) = pipe.read_to_end(&mut bytes)
        {
            eprintln!("sysbeat: update: {error}");
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}
