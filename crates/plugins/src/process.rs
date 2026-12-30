//! A command that is stopped together with whatever it started.

use std::io;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus};

/// Without it, a console window would show for a moment.
#[cfg(windows)]
pub fn hide_window(command: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
}

pub struct Process {
    child: Child,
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
        })
    }

    pub fn stop(&mut self) {
        let Ok(group) = libc::pid_t::try_from(self.child.id()) else {
            return;
        };
        // SAFETY: takes plain numbers. The child leads its group and wasn't collected yet, so its
        // id can't have gone to another process.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }

    /// Collects the command if it has ended, and stops what it left behind.
    pub fn end(&mut self) -> io::Result<Option<ExitStatus>> {
        if !self.has_ended()? {
            return Ok(None);
        }
        self.stop();
        self.child.try_wait()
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
