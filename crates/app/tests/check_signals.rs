//! A check that is ended takes the command it runs with it. It needs the real program, as the signals
//! are this process's own.

#![cfg(unix)]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn eventually<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = ready() {
            return value;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn kill(signal: &str, pid: &str) -> bool {
    let mut kill = Command::new("kill");
    kill.args([signal, pid]).stderr(Stdio::null());
    kill.status().unwrap().success()
}

#[test]
fn a_signal_ends_the_check_and_all_its_command_started() {
    for (signal, code) in [("-TERM", 143), ("-INT", 130), ("-HUP", 129)] {
        let id = std::process::id();
        let folder = std::env::temp_dir().join(format!("sysbeat-signal{signal}-{id}"));
        std::fs::create_dir_all(&folder).unwrap();
        let json = r#"{"name": "A", "command": ["sh", "run.sh"]}"#;
        std::fs::write(folder.join("sysbeat.json"), json).unwrap();
        let script = "sleep 1000 & echo $! > new; mv new pid; wait";
        std::fs::write(folder.join("run.sh"), script).unwrap();

        let mut check = Command::new(env!("CARGO_BIN_EXE_sysbeat"));
        check.arg("check").arg(&folder).stdout(Stdio::null());
        let mut check = check.spawn().unwrap();
        let pid = eventually("command", || {
            std::fs::read_to_string(folder.join("pid")).ok()
        });
        let pid = pid.trim();
        assert!(kill("-0", pid));
        assert!(kill(signal, &check.id().to_string()));
        let status = eventually("end of the check", || check.try_wait().unwrap());
        assert_eq!(status.code(), Some(code), "{signal}");
        eventually("end of the command's child", || {
            (!kill("-0", pid)).then_some(())
        });
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
