use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::install::{Failed, Steps, replace};
use super::system::{stays, tidy_at};
use super::work::WORK;
use super::*;

/// A folder of the test's own, removed with it.
struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("sysbeat-update-test-{}-{count}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn openssl(folder: &Path, args: &[&str]) {
    let output = Command::new("openssl")
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "openssl {args:?}: {said}");
}

/// A throwaway certificate with its key, in `folder`.
fn certificate(folder: &Path, name: &str) -> Vec<u8> {
    let (key, pem, der) = (
        format!("{name}.key"),
        format!("{name}.pem"),
        format!("{name}.der"),
    );
    let subject = format!("/CN={name}");
    openssl(
        folder,
        &[
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj", &subject,
            "-keyout", &key, "-out", &pem,
        ],
    );
    openssl(
        folder,
        &["x509", "-in", &pem, "-outform", "DER", "-out", &der],
    );
    fs::read(folder.join(der)).unwrap()
}

/// A release in a folder, as GitHub would serve it.
struct Served {
    folder: Temp,
    certificate: Vec<u8>,
}

impl Download for Served {
    fn download(
        &self,
        urls: &[String],
        folder: &Path,
        (_, largest): (Duration, u64),
    ) -> Result<(), String> {
        for (number, url) in urls.iter().enumerate() {
            let name = url.rsplit('/').next().unwrap();
            let from = if name.starts_with("update.txt") {
                "latest/download"
            } else {
                "download/v9.0.0"
            };
            let repo = "https://github.com/phinbits/sysbeat/releases";
            assert_eq!(*url, format!("{repo}/{from}/{name}"));
            let bytes = fs::read(self.folder.path(name)).map_err(|e| e.to_string())?;
            // As curl does.
            if bytes.len() as u64 > largest {
                return Err("too large".into());
            }
            fs::write(folder.join(number.to_string()), bytes).unwrap();
        }
        Ok(())
    }
}

fn list(version: &str, file: &[u8]) -> String {
    let hash: String = Sha256::digest(file)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let size = file.len();
    format!(
        "phinbits-update 1\napp sysbeat\nversion {version}\n\
         file Sysbeat.dmg {size} {hash}\nfile Sysbeat.exe {size} {hash}\n"
    )
}

impl Served {
    fn new() -> Self {
        let folder = Temp::new();
        let certificate = certificate(&folder.0, "own");
        Self {
            folder,
            certificate,
        }
    }

    fn publish(&self, list: &str) {
        self.sign(list, "own");
    }

    fn sign(&self, list: &str, key: &str) {
        fs::write(self.folder.path("update.txt"), list).unwrap();
        let key = format!("{key}.key");
        openssl(
            &self.folder.0,
            &[
                "dgst",
                "-sha256",
                "-sign",
                &key,
                "-out",
                "update.txt.sig",
                "update.txt",
            ],
        );
    }

    fn newer(&self, running: &str) -> Result<Option<Release>, String> {
        newer(self, &self.certificate, running)
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_certificate_is_named_by_the_sha_1_that_openssl_gives_it() {
    let folder = Temp::new();
    let der = certificate(&folder.0, "own");
    let output = Command::new("openssl")
        .args(["x509", "-in", "own.pem", "-noout", "-fingerprint", "-sha1"])
        .current_dir(&folder.0)
        .output()
        .unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    let hex = said.trim().rsplit('=').next().unwrap().replace(':', "");
    assert_eq!(signature::fingerprint(&der), hex.to_lowercase());
}

#[test]
fn only_a_higher_version_is_offered() {
    let served = Served::new();
    served.publish(&list("0.10.0", b"new"));
    let found = served.newer("0.9.3").unwrap().unwrap();
    assert_eq!((found.version.as_str(), found.size), ("0.10.0", 3));
    assert_eq!(served.newer("0.10.0"), Ok(None));
    assert_eq!(served.newer("1.0.0"), Ok(None));
}

#[test]
fn a_list_that_can_t_be_trusted_offers_nothing() {
    let served = Served::new();
    let good = list("9.0.0", b"new");
    served.publish(&good);
    assert!(served.newer("0.1.0").unwrap().is_some());

    certificate(&served.folder.0, "other");
    served.sign(&good, "other");
    assert!(served.newer("0.1.0").unwrap_err().contains("signature"));

    served.publish(&good);
    fs::write(served.folder.path("update.txt"), list("9.0.1", b"new")).unwrap();
    assert!(served.newer("0.1.0").unwrap_err().contains("signature"));

    served.publish(&good.replace("app sysbeat", "app phinkey"));
    assert!(served.newer("0.1.0").is_err());
    served.publish(&good.replace('\n', "\r\n"));
    assert!(served.newer("0.1.0").is_err());

    served.publish(&"x".repeat(70_000));
    assert!(served.newer("0.1.0").is_err());

    fs::remove_file(served.folder.path("update.txt.sig")).unwrap();
    assert!(served.newer("0.1.0").is_err());
}

#[test]
fn only_the_exact_form_of_a_list_is_read() {
    let good = list("0.2.0", b"new");
    assert!(Release::parse(good.as_bytes()).is_ok());
    let line = good.lines().nth(3).unwrap();
    let broken = [
        good.trim_end().to_owned(),
        format!("{good}\n"),
        format!("{good}{line}\n"),
        good.replace("update 1", "update 2"),
        good.replace("0.2.0", "0.2"),
        good.replace("0.2.0", "0.02.0"),
        good.replace("0.2.0", "0.2.0/.."),
        good.replace("Sysbeat.dmg", "Other.dmg"),
        good.replace(" 3 ", " +3 "),
        good.replace(" 3 ", " 0 "),
        good.replace(" 3 ", " 999999999999 "),
        good.replacen(&line[line.len() - 64..], "abc", 1),
        String::new(),
    ];
    for list in broken {
        assert!(Release::parse(list.as_bytes()).is_err(), "{list:?}");
    }
}

/// An app of one file, and a release that serves `file` for the listed one.
struct Install {
    served: Served,
    place: Temp,
    release: Release,
}

impl Install {
    fn new() -> Self {
        let served = Served::new();
        served.publish(&list("9.0.0", b"new"));
        let release = served.newer("0.1.0").unwrap().unwrap();
        let place = Temp::new();
        fs::write(place.path("app"), "old").unwrap();
        let install = Self {
            served,
            place,
            release,
        };
        install.serve(b"new");
        install
    }

    fn serve(&self, file: &[u8]) {
        fs::write(self.served.folder.path(Release::file()), file).unwrap();
    }

    fn run(&self) -> Result<(), Failed> {
        self.run_with(&|file, _| Ok(file.to_owned()), &|_| Ok(()))
    }

    fn run_with(
        &self,
        prepare: &dyn Fn(&Path, &Path) -> Result<PathBuf, String>,
        start: &dyn Fn(&Path) -> Result<(), String>,
    ) -> Result<(), Failed> {
        let steps = Steps {
            net: &self.served,
            prepare,
            start,
        };
        replace(&self.release, &self.place.path("app"), &steps)
    }

    /// Whether the old app is still somewhere in the work folder.
    fn kept_old(&self) -> bool {
        let entries = fs::read_dir(self.place.path(WORK)).into_iter().flatten();
        entries
            .flatten()
            .any(|entry| fs::read_to_string(entry.path()).is_ok_and(|text| text == "old"))
    }

    fn app(&self) -> String {
        fs::read_to_string(self.place.path("app")).unwrap()
    }

    fn is_as_before(&self) -> bool {
        self.app() == "old" && !self.place.path(WORK).exists()
    }
}

#[test]
fn the_new_app_takes_the_place_of_the_old_one() {
    let install = Install::new();
    assert_eq!(install.run(), Ok(()));
    assert_eq!(install.app(), "new");
    assert!(install.kept_old());
    tidy_at(&install.place.path("app"));
    assert!(!install.place.path(WORK).exists());
}

#[test]
fn while_one_install_runs_no_other_one_and_no_tidy_touches_it() {
    let install = Install::new();
    let meanwhile = |file: &Path, _: &Path| {
        let second = install.run();
        assert!(matches!(second, Err(Failed::Broken(why)) if why.starts_with("Another")));
        tidy_at(&install.place.path("app"));
        Ok(file.to_owned())
    };
    assert_eq!(install.run_with(&meanwhile, &|_| Ok(())), Ok(()));
    assert_eq!(install.app(), "new");
}

#[cfg(unix)]
#[test]
fn the_old_app_stays_if_it_can_t_go_back() {
    use std::os::unix::fs::PermissionsExt;

    let install = Install::new();
    let allow = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(&install.place.0, mode).unwrap();
    };
    let keep = |file: &Path, _: &Path| Ok(file.to_owned());
    let done = install.run_with(&keep, &|_| {
        allow(0o555);
        Err("no".into())
    });
    allow(0o755);
    assert!(matches!(done, Err(Failed::Stranded(_))), "{done:?}");
    assert_eq!(install.app(), "new");
    assert!(install.kept_old());

    // Neither another try nor a tidy of the same run removes it.
    assert!(matches!(install.run(), Err(Failed::Broken(why)) if why.starts_with("Another")));
    tidy_at(&install.place.path("app"));
    assert!(install.kept_old());
}

#[test]
fn a_download_that_isn_t_the_signed_file_changes_nothing() {
    let install = Install::new();
    // Of the right size, stopped halfway, too large, and none at all.
    for file in [&b"bad"[..], b"ne", b"newer"] {
        install.serve(file);
        assert!(matches!(install.run(), Err(Failed::Broken(_))), "{file:?}");
        assert!(install.is_as_before(), "{file:?}");
    }
    fs::remove_file(install.served.folder.path(Release::file())).unwrap();
    assert!(install.run().is_err());
    assert!(install.is_as_before());
}

#[test]
fn a_swap_or_a_start_that_fails_goes_back() {
    let install = Install::new();
    let gone = |_: &Path, work: &Path| Ok(work.join("not-there"));
    let swapped = install.run_with(&gone, &|_| Ok(()));
    assert!(matches!(swapped, Err(Failed::Broken(_))));
    assert!(install.is_as_before());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let allow = |mode| {
            let mode = fs::Permissions::from_mode(mode);
            fs::set_permissions(&install.place.0, mode).unwrap();
        };
        let shut = |file: &Path, _: &Path| {
            allow(0o555);
            Ok(file.to_owned())
        };
        let swapped = install.run_with(&shut, &|_| Ok(()));
        allow(0o755);
        assert!(matches!(swapped, Err(Failed::Broken(why)) if why.starts_with("Can't replace")));
        assert_eq!(install.app(), "old");
    }

    let keep = |file: &Path, _: &Path| Ok(file.to_owned());
    let started = install.run_with(&keep, &|_| Err("no".into()));
    assert_eq!(started, Err(Failed::Broken("no".into())));
    assert!(install.is_as_before());
}

#[cfg(unix)]
#[test]
fn an_app_in_a_folder_that_can_t_be_written_stays() {
    use std::os::unix::fs::PermissionsExt;

    let install = Install::new();
    let allow = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(&install.place.0, mode).unwrap();
    };
    allow(0o555);
    let done = install.run();
    allow(0o755);
    assert_eq!(done, Err(Failed::Elsewhere));
    assert!(install.is_as_before());
}

/// One that runs until its input is closed.
fn waiting() -> std::process::Child {
    let mut command = Command::new(if cfg!(windows) { "sort" } else { "cat" });
    command.stdin(std::process::Stdio::piped());
    command.stdout(std::process::Stdio::null());
    command.spawn().unwrap()
}

#[test]
fn a_process_is_waited_for_until_it_ends() {
    let mut child = waiting();
    let id = child.id();
    let (ended, waited) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        wait_for(id);
        ended.send(()).unwrap();
    });
    assert!(waited.recv_timeout(Duration::from_millis(300)).is_err());
    drop(child.stdin.take());
    child.wait().unwrap();
    waited.recv_timeout(Duration::from_secs(10)).unwrap();
}

#[test]
fn only_a_program_that_still_runs_has_stayed() {
    let mut running = waiting();
    assert!(stays(&mut running, Duration::from_millis(100)).unwrap());
    drop(running.stdin.take());
    running.wait().unwrap();
    let mut ended = waiting();
    drop(ended.stdin.take());
    ended.wait().unwrap();
    assert!(!stays(&mut ended, Duration::ZERO).unwrap());
}
