//! The network, through the `curl` that comes with macOS and Windows.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::github::{Fetch, LARGEST};
use crate::process::Process;
use crate::tools;

/// Of one question, and of all files together.
const ANSWER_TIME: Duration = Duration::from_secs(20);
const DOWNLOAD_TIME: Duration = Duration::from_secs(120);
/// An answer about a tree has up to 7 MB, says GitHub.
const LARGEST_ANSWER: u64 = 8 * 1024 * 1024;

pub struct Curl;

impl Fetch for Curl {
    fn ask(&self, url: &str) -> Result<(u16, String), String> {
        let config = format!(
            "{}header = \"Accept: application/vnd.github+json\"\n\
             header = \"X-GitHub-Api-Version: 2022-11-28\"\n\
             write-out = \"\\n%{{http_code}}\"\n",
            address(url)?
        );
        let folder = std::env::temp_dir();
        let limits = (ANSWER_TIME, LARGEST_ANSWER);
        let (_, answer) = run(&mut curl(&folder, limits)?, &config, limits)?;
        let (body, status) = answer.rsplit_once('\n').ok_or(UNREACHABLE)?;
        match status.trim().parse() {
            Ok(status @ 100..) => Ok((status, body.to_owned())),
            _ => Err(UNREACHABLE.into()),
        }
    }

    fn download(&self, urls: &[String], folder: &Path) -> Result<(), String> {
        download_files(urls, folder, (DOWNLOAD_TIME, LARGEST))
    }
}

/// Downloads each address into `folder`, as a file named by its number from 0 on. All of them
/// together have `time`, and each at most `largest` bytes.
pub fn download_files(
    urls: &[String],
    folder: &Path,
    limits: (Duration, u64),
) -> Result<(), String> {
    let mut config = "fail\nfail-early\n".to_owned();
    for (number, url) in urls.iter().enumerate() {
        config.push_str(&address(url)?);
        config.push_str(&format!("output = \"{number}\"\n"));
    }
    let (well, _) = run(&mut curl(folder, limits)?, &config, limits)?;
    if !well {
        return Err("The download from GitHub failed".into());
    }
    Ok(())
}

const UNREACHABLE: &str = "Can't reach GitHub";

/// The line of a config that names `url`. All of its parts were checked, and this makes sure that
/// nothing in one can end the line or its quotes.
fn address(url: &str) -> Result<String, String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.~/:%?=&".contains(c);
    if !url.starts_with("https://") || !url.chars().all(plain) {
        return Err("That address can't be used".into());
    }
    Ok(format!("url = \"{url}\"\n"))
}

/// It runs in `folder` and reads its config on its input.
fn curl(folder: &Path, (time, largest): (Duration, u64)) -> Result<Command, String> {
    let program = tools::curl().ok_or("curl is missing")?;
    let mut command = Command::new(program);
    // `-q` first: no settings of the user's own. The addresses go to its input.
    command
        .args(["-q", "--silent", "--globoff", "--location"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args([
            "--max-redirs",
            "3",
            "--max-time",
            &time.as_secs().to_string(),
        ])
        .args(["--max-filesize", &largest.to_string(), "--config", "-"])
        .current_dir(folder);
    Ok(command)
}

/// Runs `command` with `config` on its input, and stops it when `time` is over. Returns whether all
/// went well, and what it said, up to `largest` bytes.
fn run(
    command: &mut Command,
    config: &str,
    (time, largest): (Duration, u64),
) -> Result<(bool, String), String> {
    const CANT: &str = "Can't run curl";
    let deadline = Instant::now() + time;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut process = Process::start(command).map_err(|_| CANT)?;
    let output = process.output();
    let reader = std::thread::spawn(move || {
        let mut said = Vec::new();
        // What was read until then is as good as nothing if this fails.
        let _ = output.map(|output| output.take(largest).read_to_end(&mut said));
        said
    });
    let written = process.input().map(|mut i| i.write_all(config.as_bytes()));
    let mut late = false;
    let status = loop {
        if let Some(status) = process.end().map_err(|_| CANT)? {
            break status;
        }
        if !late && Instant::now() >= deadline {
            late = true;
            process.stop();
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let said = reader.join().map_err(|_| CANT)?;
    if late {
        return Err("GitHub took too long".into());
    }
    if !matches!(written, Some(Ok(()))) {
        return Err(CANT.into());
    }
    Ok((
        status.success(),
        String::from_utf8_lossy(&said).into_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn shell(
        script: &str,
        config: &str,
        limits: (Duration, u64),
    ) -> Result<(bool, String), String> {
        run(Command::new("sh").args(["-c", script]), config, limits)
    }

    #[cfg(unix)]
    #[test]
    fn what_a_program_said_and_whether_it_did_well_are_told_apart() {
        let limits = (ANSWER_TIME, 100);
        let said = |well, text: &str| Ok((well, text.to_owned()));
        assert_eq!(shell("cat", "its config", limits), said(true, "its config"));
        let failing = "cat > /dev/null; echo no; exit 22";
        assert_eq!(shell(failing, "x", limits), said(false, "no\n"));
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_never_ends_is_cut_and_stopped() {
        let endless = "cat > /dev/null; yes; sleep 1000 > /dev/null";
        let (_, said) = shell("cat > /dev/null; yes", "", (ANSWER_TIME, 9)).unwrap();
        assert_eq!(said, "y\ny\ny\ny\ny");
        let late = shell(endless, "", (Duration::from_millis(50), 9));
        assert_eq!(late, Err("GitHub took too long".into()));
    }

    #[test]
    fn an_address_can_t_become_an_option() {
        assert!(address("https://api.github.com/repos/a/b/commits/HEAD?per_page=1&page=2").is_ok());
        for bad in [
            "http://github.com/a",
            "file:///etc/passwd",
            "--output",
            "https://github.com/a\"\noutput = \"x",
            "https://github.com/a\\",
            "https://github.com/a b",
        ] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }
}
