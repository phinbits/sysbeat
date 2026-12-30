use std::time::{Duration, Instant};

use sysbeat_core::{Ask, Flags, Meter, Picked};

use crate::manifest::Manifest;
use crate::recent;
use crate::runner::Runner;

/// Stays, and says what it got and which process it is.
const SCRIPT: &str = r#"value="$SYSBEAT_OPTION_UNIT $SYSBEAT_OPTION_LOUD $$"
printf '{"value": "%s"}\n' "$value"
sleep 1000"#;

fn manifest() -> Manifest {
    let json = format!(
        r#"{{"name": "T", "command": ["sh", "-c", {SCRIPT:?}], "interval": 600,
            "options": [{{"id": "loud", "name": "Loud", "default": false}},
                {{"id": "unit", "name": "Unit", "default": "c",
                  "choices": [{{"id": "c", "name": "C"}}, {{"id": "f", "name": "F"}}]}}]}}"#
    );
    let folder = std::env::temp_dir().join(format!("options-{}", std::process::id()));
    let mut manifest = Manifest::parse(&folder, &json).unwrap().remove(0);
    manifest.folder = std::env::temp_dir();
    manifest
}

fn said(runner: &mut Runner, start: &str) -> String {
    let since = Instant::now();
    loop {
        let ask = Ask {
            now: Instant::now(),
            toggles: Flags::default(),
            full: true,
        };
        let text = runner.read(ask).unwrap().text.unwrap_or_default();
        if text.starts_with(start) {
            return text;
        }
        assert!(since.elapsed() < Duration::from_secs(20), "{text}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_changed_option_runs_the_command_again_at_once() {
    let first: Picked = [0; 6];
    let other: Picked = [1, 1, 0, 0, 0, 0];
    let manifest = manifest();
    let mut runner = Runner::start(&manifest);
    runner.configure(first, None);
    let before = said(&mut runner, "c 0 ");
    runner.configure(first, None);
    runner.configure(other, None);
    let after = said(&mut runner, "f 1 ");
    assert_ne!(before.rsplit(' ').next(), after.rsplit(' ').next());
    drop(runner);
    // What was said with other options is no answer.
    let own = (&Vec::new(), manifest.interval);
    assert!(recent::recall(&manifest, own).is_none());
}
