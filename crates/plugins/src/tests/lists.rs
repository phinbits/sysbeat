//! Files with lists of modules and of styles.

use std::path::Path;

use sysbeat_core::{Backing, BarWidth, Coloring, LabelAt, Part, Style};

use crate::Problem;
use crate::contents::{Contents, parse};

fn read(json: &str) -> Result<Contents, String> {
    parse(Path::new("/plugins/alice-all"), json)
}

#[cfg(unix)]
#[test]
fn a_pipe_in_place_of_the_file_is_not_waited_for() {
    use std::os::unix::ffi::OsStrExt;
    let folder = std::env::temp_dir().join(format!("sysbeat-pipe-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let pipe = folder.join(crate::FILE);
    let pipe = std::ffi::CString::new(pipe.as_os_str().as_bytes()).unwrap();
    // SAFETY: `pipe` is a text that ends with a zero.
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    let (send, read) = std::sync::mpsc::channel();
    let own = folder.clone();
    std::thread::spawn(move || send.send(crate::contents::read(&own).map(|c| c.name)));
    let read = read.recv_timeout(std::time::Duration::from_secs(20));
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(read, Ok(Err("sysbeat.json isn't a file".to_owned())));
}

#[test]
fn a_file_is_one_module_or_lists() {
    let one = read(r#"{"name": "One", "command": ["a"]}"#).unwrap();
    assert_eq!(
        (one.name.as_str(), one.list, one.modules.len()),
        ("One", false, 1)
    );
    let based = read(r#"{"based_on": "claude"}"#).unwrap();
    assert_eq!(based.name, "Claude");
    let lists = r#"{"name": "All", "profiles": [{}],
        "modules": [{"id": "a", "name": "A", "command": ["./a.sh"]},
            {"id": "use", "based_on": "claude"}],
        "styles": [{"id": "neon", "name": "Neon", "bar_width": "wide"}]}"#;
    let lists = read(lists).unwrap();
    assert_eq!(
        (lists.name.as_str(), lists.list, lists.styles.len()),
        ("All", true, 1)
    );
    let infos: Vec<_> = lists.modules.iter().map(|m| m.describe()).collect();
    let keys: Vec<_> = infos.iter().map(|i| (i.key, i.name)).collect();
    assert_eq!(
        keys,
        [
            ("plugin.alice-all.a", "A"),
            ("plugin.alice-all.use", "Claude")
        ]
    );
    assert_eq!(infos[1].command, Some("sysbeat usage claude"));
    assert_eq!(
        infos[1].shortest.as_secs(),
        300,
        "the app's own usage keeps its pace"
    );
}

#[test]
fn a_bad_list_file_says_what_is_wrong() {
    let modules = |list: &str| read(&format!(r#"{{"name": "A", "modules": {list}}}"#)).unwrap_err();
    let a = r#"{"id": "a", "name": "A", "command": ["a"]}"#;
    assert_eq!(modules("[]"), "modules isn't a list of 1 to 8 entries");
    assert_eq!(
        modules(&format!("[{}]", [a; 9].join(","))),
        "modules isn't a list of 1 to 8 entries"
    );
    assert_eq!(
        modules(&format!("[{a}, {a}]")),
        "modules has the id a twice"
    );
    assert!(modules(r#"[{"name": "A", "command": ["a"]}]"#).contains("a module needs an id"));
    assert!(modules(r#"[{"id": "a.b", "name": "A", "command": ["a"]}]"#).contains("id"));
    assert_eq!(
        modules(&format!(r#"[{a}, {{"id": "b", "name": "B"}}]"#)),
        "module b: command isn't a list of texts"
    );
    let nested = r#"[{"id": "a", "name": "A", "command": ["a"], "instances": []}]"#;
    assert_eq!(
        modules(nested),
        "module a: an entry of modules can't have instances"
    );
    let mixed = format!(r#"{{"name": "A", "command": ["a"], "modules": [{a}]}}"#);
    assert_eq!(
        read(&mixed).unwrap_err(),
        "command belongs in an entry of modules"
    );
    let nameless = format!(r#"{{"modules": [{a}]}}"#);
    assert_eq!(read(&nameless).unwrap_err(), "name is missing");
    let hand = parse(Path::new("/plugins/a b"), r#"{"name": "A", "styles": []}"#);
    assert!(hand.unwrap_err().starts_with("name its folder"));
}

fn styles(entries: &str) -> Result<Vec<crate::SharedStyle>, String> {
    read(&format!(r#"{{"name": "A", "styles": [{entries}]}}"#)).map(|c| c.styles)
}

#[test]
fn a_style_sets_only_the_values_it_has() {
    let all = styles(
        r##"{"id": "a", "name": "All", "parts": ["bar", "value"], "label_position": "beside",
            "bar_width": "wide", "bar_box": "shared", "bar_corners": "square", "limits": "apart",
            "colors": [[0, "green"], [80, "#ff0000"]]},
            {"id": "b", "name": "Thin", "bar_width": "thin"}"##,
    )
    .unwrap();
    let mut style = Style::default();
    assert!(!all[0].values.are_in(&style));
    all[0].values.apply(&mut style);
    assert!(all[0].values.are_in(&style) && !all[1].values.are_in(&style));
    let shown: Vec<Part> = style
        .bars
        .order
        .parts()
        .into_iter()
        .filter(|p| style.parts.has(*p))
        .collect();
    assert_eq!(shown, [Part::Bar, Part::Value]);
    assert_eq!(
        (style.bars.label, style.bars.backing),
        (LabelAt::Beside, Backing::Shared)
    );
    assert!(matches!(style.color, Coloring::Levels(_)));
    let before = style;
    all[1].values.apply(&mut style);
    assert_eq!(style.bars.width, BarWidth::Thin);
    style.bars.width = before.bars.width;
    assert_eq!(style, before, "the rest is left alone");
}

#[test]
fn a_bad_style_says_what_is_wrong() {
    let problem = |more: &str| styles(&format!(r#"{{"id": "a", "name": "A"{more}}}"#)).unwrap_err();
    assert_eq!(problem(""), "style a: it sets nothing");
    assert_eq!(
        problem(r#", "bar_width": "huge""#),
        "style a: bar_width isn't one of thin, medium, wide"
    );
    assert_eq!(
        problem(r#", "bar_box": 1"#),
        "style a: bar_box isn't one of none, each, shared"
    );
    assert_eq!(
        problem(r#", "parts": ["label"]"#),
        "style a: parts needs one besides the label"
    );
    assert_eq!(
        problem(r#", "parts": ["bar", "bar"]"#),
        "style a: parts has one twice"
    );
    let parts = "style a: parts isn't a list of label, value, bar, pie, chart";
    for bad in [r#""bar""#, r#"["knob"]"#, "[1]"] {
        assert_eq!(problem(&format!(r#", "parts": {bad}"#)), parts);
    }
    assert!(problem(r#", "colors": "mauve""#).contains("colors isn't"));
    let one = r#"{"id": "a", "name": "A", "bar_width": "thin"}"#;
    assert_eq!(
        styles(&format!("{one}, {one}")).unwrap_err(),
        "styles has the id a twice"
    );
    let twin = one.replace(r#""id": "a""#, r#""id": "b""#);
    assert_eq!(
        styles(&format!("{one}, {twin}")).unwrap_err(),
        "styles has the name A twice"
    );
}

#[test]
fn a_folder_with_the_old_file_says_to_rename_it() {
    let root = std::env::temp_dir().join(format!("sysbeat-old-{}", std::process::id()));
    std::fs::create_dir_all(root.join("weather")).unwrap();
    std::fs::write(
        root.join("weather/plugin.json"),
        r#"{"name": "A", "command": ["a"]}"#,
    )
    .unwrap();
    let found = super::find(&root);
    assert!(found.modules.is_empty() && found.plugins.is_empty());
    let problems: Vec<_> = found.problems.iter().map(Problem::to_string).collect();
    assert_eq!(
        problems,
        ["Plugin weather: rename its plugin.json to sysbeat.json"]
    );
    std::fs::remove_dir_all(&root).unwrap();
}
