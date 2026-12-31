use std::fs;

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use super::*;
use crate::system::run_within;

#[test]
fn only_a_bundle_in_its_own_place_can_be_replaced() {
    let bundle = |program| bundle_of(Path::new(program));
    let app = "/Applications/Sysbeat.app";
    assert_eq!(
        bundle("/Applications/Sysbeat.app/Contents/MacOS/sysbeat"),
        Some(PathBuf::from(app))
    );
    assert_eq!(bundle("/work/target/release/sysbeat"), None);
    assert_eq!(
        bundle("/private/var/x/AppTranslocation/1/d/Sysbeat.app/Contents/MacOS/sysbeat"),
        None
    );
}

/// A disk image with an app that has no certificate's signature.
fn image(work: &Path, id: &str, version: &str) -> PathBuf {
    let source = work.join(format!("source-{version}"));
    let contents = source.join(BUNDLE).join("Contents");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::copy("/usr/bin/true", contents.join("MacOS/sysbeat")).unwrap();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{id}</string>
<key>CFBundleExecutable</key><string>sysbeat</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
</dict></plist>"#
    );
    fs::write(contents.join("Info.plist"), plist).unwrap();
    let mut sign = Command::new("/usr/bin/codesign");
    run(sign
        .args(["--force", "--sign", "-"])
        .arg(source.join(BUNDLE)))
    .unwrap();
    let image = work.join(format!("{version}.dmg"));
    let mut create = Command::new("/usr/bin/hdiutil");
    create.args(["create", "-quiet", "-fs", "HFS+", "-srcfolder"]);
    run(create.arg(&source).arg(&image)).unwrap();
    image
}

#[test]
fn a_tool_that_hangs_is_stopped_with_what_it_started() {
    let file = std::env::temp_dir().join(format!("sysbeat-hang-test-{}", std::process::id()));
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", r#"sleep 60 & echo $! > "$0"; wait"#]);
    let said = run_within(shell.arg(&file), Duration::from_secs(1)).unwrap_err();
    assert!(said.ends_with("took too long"), "{said}");
    let started = fs::read_to_string(&file).unwrap().trim().parse().unwrap();
    // Returns as soon as it is gone, and after half a minute at the latest.
    let waited = std::time::Instant::now();
    crate::system::wait_for(started);
    assert!(waited.elapsed() < Duration::from_secs(10));
    fs::remove_file(file).unwrap();
}

/// A throwaway app that needs macOS `minimum` and whose program is this script.
fn app(folder: &Path, minimum: &str, script: &str) -> PathBuf {
    let app = folder.join(BUNDLE);
    let _ = fs::remove_dir_all(&app);
    let contents = app.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>LSMinimumSystemVersion</key><string>{minimum}</string>
</dict></plist>"#
    );
    fs::write(contents.join("Info.plist"), plist).unwrap();
    let program = contents.join("MacOS/sysbeat");
    fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    app
}

#[test]
fn a_new_app_that_can_t_run_here_is_refused() {
    let folder = std::env::temp_dir().join(format!("sysbeat-runs-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let says = r#"[ "$1" = version ] && echo 9.0.0"#;
    let check = |minimum, script| runs_here(&app(&folder, minimum, script), "9.0.0");
    assert_eq!(check("13.0", says), Ok(()));
    let newer = check("99.0", says).unwrap_err();
    assert!(newer.contains("needs macOS 99.0"), "{newer}");
    // Ends at once: with a failure, silently, or as another version.
    for script in ["exit 1", "exit 0", "echo 8.0.0"] {
        assert!(check("13.0", script).is_err(), "{script}");
    }
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn an_image_left_open_in_the_work_folder_is_closed_and_removed() {
    let folder = std::env::temp_dir().join(format!("sysbeat-left-test-{}", std::process::id()));
    let _ = crate::work::clear(&folder.join(crate::work::WORK));
    let _ = fs::remove_dir_all(&folder);
    let work = folder.join(crate::work::WORK);
    fs::create_dir_all(&work).unwrap();
    let image = image(&folder, BUNDLE_ID, "9.0.0");
    let mut attach = Command::new("/usr/bin/hdiutil");
    attach.args(["attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint"]);
    run(attach.arg(work.join(IMAGE)).arg(image)).unwrap();
    crate::system::tidy_at(&folder.join("Sysbeat.app"));
    assert!(!work.exists());
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_disk_that_can_t_exchange_is_told_apart() {
    let folder = std::env::temp_dir().join(format!("sysbeat-fat-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let mount = folder.join("disk");
    fs::create_dir_all(&mount).unwrap();
    let image = folder.join("fat.dmg");
    let mut create = Command::new("/usr/bin/hdiutil");
    create.args(["create", "-quiet", "-fs", "MS-DOS", "-size", "8m"]);
    run(create.arg(&image)).unwrap();
    let mut attach = Command::new("/usr/bin/hdiutil");
    attach.args(["attach", "-quiet", "-nobrowse", "-mountpoint"]);
    run(attach.arg(&mount).arg(&image)).unwrap();
    let [old, new] = ["old.app", "new.app"].map(|name| mount.join(name));
    for app in [&old, &new] {
        fs::create_dir_all(app.join("Contents")).unwrap();
    }
    let answer = exchange(&old, &new);
    let both = old.is_dir() && new.is_dir();
    detach(&mount).unwrap();
    assert!(matches!(answer, Ok(false)), "{answer:?}");
    assert!(both);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn only_this_release_signed_with_the_certificate_is_taken() {
    let work = std::env::temp_dir().join(format!("sysbeat-image-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir(&work).unwrap();
    let release = Release {
        version: "9.0.0".into(),
        size: 1,
        sha256: String::new(),
    };
    let cases = [
        ("other.app", "9.0.0", "CFBundleIdentifier"),
        (BUNDLE_ID, "8.0.0", "CFBundleShortVersionString"),
        (BUNDLE_ID, "9.0.0", "codesign"),
    ];
    for (i, (id, version, why)) in cases.into_iter().enumerate() {
        let folder = work.join(i.to_string());
        fs::create_dir(&folder).unwrap();
        let image = image(&folder, id, version);
        let said = prepare(&image, &folder, (&release, b"no certificate")).unwrap_err();
        assert!(said.contains(why), "{said}");
    }
    fs::remove_dir_all(&work).unwrap();
}
