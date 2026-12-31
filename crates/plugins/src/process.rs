//! A command that is stopped together with whatever it started.

use std::io;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus};

/// Without it, a console window would show for a moment.
#[cfg(windows)]
pub fn hide_window(command: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
}

pub struct Process {
    child: Child,
    /// Once it is collected. Its id may then belong to another.
    #[cfg(unix)]
    ended: Option<ExitStatus>,
    #[cfg(windows)]
    job: windows::Job,
}

#[cfg(unix)]
impl Process {
    /// Starts it as the leader of a process group of its own.
    pub fn start(command: &mut Command) -> io::Result<Self> {
        std::os::unix::process::CommandExt::process_group(command, 0);
        Ok(Self {
            child: command.spawn()?,
            ended: None,
        })
    }

    /// The same, and a signal that [`stop_on_signals`] catches stops it too. One command at a time.
    pub fn start_watched(command: &mut Command) -> io::Result<Self> {
        signals::starting();
        let started = Self::start(command);
        signals::started(started.as_ref().ok().and_then(Self::group));
        started
    }

    /// Waits until nothing of it runs any more. Does nothing once it was collected.
    pub fn stop(&mut self) {
        if let Some(group) = self.group().filter(|_| self.ended.is_none()) {
            signals::kill(group);
        }
    }

    fn group(&self) -> Option<libc::pid_t> {
        libc::pid_t::try_from(self.child.id()).ok()
    }

    /// Collects the command if it has ended, and stops what it left behind.
    pub fn end(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.ended.is_some() || !self.has_ended()? {
            return Ok(self.ended);
        }
        self.stop();
        // Collecting it gives up its id.
        if let Some(group) = self.group() {
            signals::release(group);
        }
        self.ended = self.child.try_wait()?;
        Ok(self.ended)
    }

    /// Without collecting it, which would give up its id.
    fn has_ended(&self) -> io::Result<bool> {
        let options = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
        // SAFETY: `info` is a valid out pointer, and all zeroes is a valid value of it. The process
        // id in it stays 0 while the child runs.
        unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            if libc::waitid(libc::P_PID, self.child.id(), &mut info, options) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(info.si_pid() != 0)
        }
    }
}

#[cfg(windows)]
impl Process {
    /// Starts it in a job of its own, without a console window.
    pub fn start(command: &mut Command) -> io::Result<Self> {
        hide_window(command);
        let job = windows::Job::new()?;
        let mut child = command.spawn()?;
        // What it starts before this line stays outside, but it has hardly begun.
        if let Err(error) = job.take(&child) {
            child.kill()?;
            return Err(error);
        }
        Ok(Self { child, job })
    }

    /// The job ends with this app in any way, so a signal needs nothing more.
    pub fn start_watched(command: &mut Command) -> io::Result<Self> {
        Self::start(command)
    }

    pub fn stop(&mut self) {
        self.job.stop();
    }

    /// Collects the command if it has ended, and stops what it left behind.
    pub fn end(&mut self) -> io::Result<Option<ExitStatus>> {
        let status = self.child.try_wait()?;
        if status.is_some() {
            self.stop();
        }
        Ok(status)
    }
}

impl Process {
    pub fn input(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    pub fn output(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    /// Only for a command that was given a pipe for it.
    pub fn errors(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }
}

#[cfg(unix)]
pub use signals::stop_on_signals;

/// A process group outlives whoever started it, so a signal that would end this process has to stop
/// the watched command first.
#[cfg(unix)]
mod signals {
    use std::sync::atomic::{AtomicI32, Ordering::SeqCst};

    /// A watched command's group if above 0. A signal that arrives while one starts is kept as its
    /// negated exit code, which is below all of these.
    static WATCHED: AtomicI32 = AtomicI32::new(NONE);
    const NONE: i32 = 0;
    const STARTING: i32 = -1;
    /// The handler has the group, and ends the process.
    const CLAIMED: i32 = -2;

    /// Has SIGINT, SIGTERM and SIGHUP stop the watched command and end this process. For a mode
    /// that runs nothing else: the app keeps what these signals do.
    pub fn stop_on_signals() {
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            catch(signal);
        }
    }

    /// Leaves one alone that is ignored, as `nohup` has it.
    fn catch(signal: libc::c_int) {
        if is_ignored(signal) {
            return;
        }
        let handler = end as extern "C" fn(libc::c_int);
        // SAFETY: the handler only uses an atomic, `kill`, `poll`, `pause` and `_exit`, which are
        // safe in a signal handler. A command starts with the default for a caught signal.
        unsafe { libc::signal(signal, handler as libc::sighandler_t) };
    }

    fn is_ignored(signal: libc::c_int) -> bool {
        // SAFETY: `now` is a valid out pointer, and all zeroes is a valid value of it. Without a new
        // action the call only asks.
        unsafe {
            let mut now: libc::sigaction = std::mem::zeroed();
            let asked = libc::sigaction(signal, std::ptr::null(), &mut now);
            asked == 0 && now.sa_sigaction == libc::SIG_IGN
        }
    }

    extern "C" fn end(signal: libc::c_int) {
        let code = 128 + signal;
        let mut now = WATCHED.load(SeqCst);
        loop {
            let next = match now {
                NONE => exit(code),
                STARTING => -code,
                1.. => CLAIMED,
                _ => return,
            };
            match WATCHED.compare_exchange(now, next, SeqCst, SeqCst) {
                Ok(group) if next == CLAIMED => {
                    kill(group);
                    exit(code);
                }
                Ok(_) => return,
                Err(changed) => now = changed,
            }
        }
    }

    pub fn starting() {
        WATCHED.store(STARTING, SeqCst);
    }

    /// `group` is `None` if the command didn't start.
    pub fn started(group: Option<libc::pid_t>) {
        let before = WATCHED.swap(group.unwrap_or(NONE), SeqCst);
        if before < CLAIMED {
            if let Some(group) = group {
                kill(group);
            }
            exit(-before);
        }
    }

    /// Before the leader of `group` is collected. Waits for the end if the handler has it.
    pub fn release(group: libc::pid_t) {
        if WATCHED.compare_exchange(group, NONE, SeqCst, SeqCst) == Err(CLAIMED) {
            loop {
                // SAFETY: takes nothing, and only waits for a signal.
                unsafe { libc::pause() };
            }
        }
    }

    /// Only for a group whose leader wasn't collected, so that its id can't have gone to another.
    ///
    /// A process that is being forked misses the signal, so this repeats it until nothing is left to
    /// get it. That takes a few milliseconds, unless the system can't end a process now.
    pub fn kill(group: libc::pid_t) {
        const TRIES: u32 = 500;
        for _ in 0..TRIES {
            // SAFETY: takes plain numbers. It fails once none of the group runs any more.
            if unsafe { libc::kill(-group, libc::SIGKILL) } != 0 {
                return;
            }
            // SAFETY: with no entries it only waits, here for a millisecond.
            unsafe { libc::poll(std::ptr::null_mut(), 0, 1) };
        }
    }

    fn exit(code: i32) -> ! {
        // SAFETY: takes a plain number. It runs nothing more of this process.
        unsafe { libc::_exit(code) }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn an_ignored_signal_stays_ignored() {
            // Nothing else here uses this one.
            let signal = libc::SIGUSR2;
            // SAFETY: takes plain numbers, and neither of them is a handler.
            unsafe { libc::signal(signal, libc::SIG_IGN) };
            catch(signal);
            assert!(is_ignored(signal));
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::io::Read;
    use std::os::fd::AsRawFd;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    use super::*;

    /// A single signal misses a process that is being forked just then.
    #[test]
    fn a_stopped_command_leaves_nothing_that_it_was_just_starting() {
        for round in 0..100 {
            let mut command = Command::new("sh");
            command.args(["-c", "echo up; sleep 1000"]);
            command.stdout(Stdio::piped());
            let mut process = Process::start(&mut command).unwrap();
            let mut output = process.output().unwrap();
            output.read_exact(&mut [0; 3]).unwrap();
            // The shell forks within these moments, so some round stops it in the middle of that.
            let (said, moment) = (Instant::now(), Duration::from_micros(5 * round));
            while said.elapsed() < moment {
                std::hint::spin_loop();
            }
            process.stop();
            let mut end = libc::pollfd {
                fd: output.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: `end` is one valid entry.
            let ended = unsafe { libc::poll(&mut end, 1, 20_000) } == 1;
            // Whatever is left, before this test fails.
            process.stop();
            process.child.wait().unwrap();
            assert!(ended, "round {round}: something still has the output");
        }
    }

    /// `waitid` fails for a child that was collected, and its id may be another's.
    #[test]
    fn a_collected_command_keeps_its_status_and_is_not_asked_for_again() {
        let mut process = Process::start(Command::new("sh").args(["-c", "exit 3"])).unwrap();
        let start = Instant::now();
        let status = loop {
            if let Some(status) = process.end().unwrap() {
                break status;
            }
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        };
        process.stop();
        assert_eq!(status.code(), Some(3));
        assert_eq!(process.end().unwrap(), Some(status));
    }
}

#[cfg(windows)]
mod windows {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::Child;
    use std::ptr::null;

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    /// Ends its processes when it is dropped, and when this app ends in any way.
    pub struct Job(OwnedHandle);

    impl Job {
        pub fn new() -> io::Result<Self> {
            // SAFETY: takes no input. It returns a handle to close, or null.
            let handle = unsafe { CreateJobObjectW(null(), null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the handle is valid and owned by nobody else.
            let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `limits` is what this class of information wants, of the size given.
            let set = unsafe {
                SetInformationJobObject(
                    job.0.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of_val(&limits) as u32,
                )
            };
            succeeded(set)?;
            Ok(job)
        }

        pub fn take(&self, child: &Child) -> io::Result<()> {
            // SAFETY: both handles are open.
            succeeded(unsafe {
                AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle())
            })
        }

        pub fn stop(&self) {
            // SAFETY: the handle is open.
            if let Err(error) = succeeded(unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) })
            {
                eprintln!("sysbeat: plugin: {error}");
            }
        }
    }

    fn succeeded(result: i32) -> io::Result<()> {
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
