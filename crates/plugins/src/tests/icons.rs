//! The `icon` key: where it can stand, which one counts, and what is refused.

use std::path::{Path, PathBuf};

use sysbeat_core::Info;

use crate::contents::{Contents, read};
use crate::{FILE, Records, bundled, drawing};

/// A plugin's folder of its own for one test.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let name = format!("sysbeat-icon-{test}-{}", std::process::id());
        let root = std::env::temp_dir().join(name);
        std::fs::create_dir_all(root.join("plugin")).unwrap();
        Self(root)
    }

    fn plugin(&self) -> PathBuf {
        self.0.join("plugin")
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.plugin().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, json: &str) -> Result<Contents, String> {
        self.write(FILE, json);
        read(&self.plugin())
    }

    /// Why a module that names `path` can't be used.
    fn problem(&self, path: &str) -> String {
        self.read(&one(&format!(r#", "icon": "{path}""#)))
            .unwrap_err()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn one(more: &str) -> String {
    format!(r#"{{"name": "A", "command": ["a"]{more}}}"#)
}

/// An image with a line of this length, which tells them apart.
fn line(length: u32) -> String {
    format!(r#"<svg viewBox="0 0 16 16" stroke="currentColor"><path d="M1 1h{length}"/></svg>"#)
}

fn drawn(length: u32) -> String {
    drawing(&line(length)).unwrap()
}

/// The drawing of each module, the plug as `None`.
fn icons(contents: &Contents) -> Vec<Option<String>> {
    let drawing = |m: &crate::manifest::Manifest| {
        let icon = m.describe().icon;
        (icon != Info::PERCENT.icon).then(|| icon.to_owned())
    };
    contents.modules.iter().map(drawing).collect()
}

fn bundled_drawing(name: &str) -> String {
    bundled::icon(name).unwrap().unwrap().drawing
}

#[test]
fn a_one_module_file_has_one_for_the_plugin_and_its_instances() {
    let folder = Folder::new("one");
    folder.write("art/a.svg", &line(2));
    let plain = folder.read(&one("")).unwrap();
    assert_eq!((icons(&plain), plain.drawing()), (vec![None], None));
    let own = folder.read(&one(r#", "icon": "art/a.svg""#)).unwrap();
    assert_eq!(
        (icons(&own), own.drawing()),
        (vec![Some(drawn(2))], Some(&*drawn(2)))
    );
    let two = r#", "icon": "art/a.svg",
        "instances": [{"id": "a", "name": "A"}, {"id": "b", "name": "B", "icon": "no.svg"}]"#;
    let two = folder.read(&one(two)).unwrap();
    assert_eq!(icons(&two), vec![Some(drawn(2)); 2]);
}

#[test]
fn a_module_of_a_list_takes_its_own_then_its_base_s_then_the_plugin_s() {
    let folder = Folder::new("list");
    folder.write("own.svg", &line(2));
    folder.write("all.svg", &line(3));
    let modules = r#""modules": [
        {"id": "own", "based_on": "claude", "icon": "own.svg"},
        {"id": "based", "based_on": "claude"},
        {"id": "plain", "name": "P", "command": ["p"]}]"#;
    let all = folder
        .read(&format!(r#"{{"name": "L", "icon": "all.svg", {modules}}}"#))
        .unwrap();
    let claude = bundled_drawing("claude");
    assert_eq!(
        icons(&all),
        [Some(drawn(2)), Some(claude.clone()), Some(drawn(3))]
    );
    assert_eq!(all.drawing(), Some(&*drawn(3)));
    let without = folder
        .read(&format!(r#"{{"name": "L", {modules}}}"#))
        .unwrap();
    assert_eq!(icons(&without), [Some(drawn(2)), Some(claude), None]);
    assert_eq!(without.drawing(), None);
}

#[test]
fn each_bundled_one_has_an_icon_that_a_plugin_based_on_it_gets_and_may_replace() {
    let folder = Folder::new("based");
    folder.write("own.svg", &line(2));
    let mut seen = Vec::new();
    for name in bundled::names() {
        let json = rune_json::parse_owned(bundled::json(name).unwrap()).unwrap();
        assert_eq!(json.get("icon").and_then(|v| v.as_str()), Some("icon.svg"));
        let own = bundled::all_manifests().find(|m| m.bundled == Some(name));
        let own = own.unwrap().describe().icon;
        assert_ne!(own, Info::PERCENT.icon);
        assert!(!seen.contains(&own), "{name}");
        seen.push(own);
        let based = folder
            .read(&format!(r#"{{"based_on": "{name}"}}"#))
            .unwrap();
        assert_eq!(icons(&based), [Some(own.to_owned())]);
    }
    let replaced = folder.read(r#"{"based_on": "claude", "icon": "own.svg"}"#);
    assert_eq!(icons(&replaced.unwrap()), [Some(drawn(2))]);
}

#[test]
fn a_bad_icon_says_what_is_wrong_and_where() {
    let folder = Folder::new("where");
    let bad = r#"{"name": "L", "icon": "no.svg", "styles":
        [{"id": "a", "name": "A", "bar_width": "wide"}]}"#;
    assert!(folder.read(bad).unwrap_err().starts_with("no.svg: "));
    let bad = r#"{"name": "L", "modules": [{"id": "a", "name": "A", "command": ["a"],
        "icon": "no.svg"}]}"#;
    let why = folder.read(bad).unwrap_err();
    assert!(why.starts_with("module a: no.svg: "), "{why}");
}

#[test]
fn only_an_svg_file_inside_the_folder_is_read() {
    let folder = Folder::new("path");
    std::fs::write(folder.0.join("out.svg"), line(2)).unwrap();
    folder.write("a.png", &line(2));
    let bad = "icon isn't the path of an .svg file in the plugin's folder";
    for path in ["../out.svg", "/etc/a.svg", "a\\\\b.svg", "a.png", ""] {
        assert_eq!(folder.problem(path), bad, "{path}");
    }
    assert_eq!(folder.read(&one(r#", "icon": 1"#)).unwrap_err(), bad);
    assert!(folder.problem("no.svg").starts_with("no.svg: "));
    assert!(
        folder
            .problem("no/a.svg")
            .starts_with("no/a.svg is in a folder")
    );
    folder.write("A.SVG", &line(2));
    assert!(folder.read(&one(r#", "icon": "A.SVG""#)).is_ok());
    folder.write("dir.svg/a", "");
    assert_eq!(folder.problem("dir.svg"), "dir.svg isn't a file");
}

#[test]
fn a_file_larger_than_the_filter_takes_is_refused() {
    let folder = Folder::new("large");
    let padded = |size: usize| line(2) + &" ".repeat(size - line(2).len());
    folder.write("most.svg", &padded(16 * 1024));
    folder.write("more.svg", &padded(16 * 1024 + 1));
    assert!(folder.read(&one(r#", "icon": "most.svg""#)).is_ok());
    assert_eq!(folder.problem("more.svg"), "more.svg is over 16 KiB");
}

#[cfg(unix)]
#[test]
fn a_link_is_not_followed() {
    use std::os::unix::fs::symlink;
    let folder = Folder::new("link");
    folder.write("in/a.svg", &line(2));
    symlink("in/a.svg", folder.plugin().join("a.svg")).unwrap();
    symlink("in", folder.plugin().join("linked")).unwrap();
    assert_eq!(folder.problem("a.svg"), "a.svg is a link");
    let why = folder.problem("linked/a.svg");
    assert_eq!(why, "linked/a.svg is in a folder that is missing or a link");
}

#[cfg(unix)]
#[test]
fn the_plugin_s_folder_may_be_a_link() {
    let folder = Folder::new("linked");
    folder.write("in/a.svg", &line(2));
    folder.write(FILE, &one(r#", "icon": "in/a.svg""#));
    let link = folder.0.join("link");
    std::os::unix::fs::symlink("plugin", &link).unwrap();
    let icon = read(&link).unwrap().icon.unwrap();
    assert_eq!(icon.drawing, drawn(2));
}

#[cfg(unix)]
#[test]
fn a_pipe_is_not_waited_for() {
    use std::os::unix::ffi::OsStrExt;
    let folder = Folder::new("pipe");
    let pipe = folder.plugin().join("a.svg");
    let pipe = std::ffi::CString::new(pipe.as_os_str().as_bytes()).unwrap();
    // SAFETY: `pipe` is a text that ends with a zero.
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    folder.write(FILE, &one(r#", "icon": "a.svg""#));
    let (send, got) = std::sync::mpsc::channel();
    let own = folder.plugin();
    std::thread::spawn(move || send.send(read(&own).map(|c| c.name)));
    // Bounds a hang, which would be the failure.
    let got = got.recv_timeout(std::time::Duration::from_secs(20));
    assert_eq!(got, Ok(Err("a.svg isn't a file".to_owned())));
}

fn refused(inside: &str) -> String {
    let svg = format!(r#"<svg viewBox="0 0 16 16">{inside}</svg>"#);
    drawing(&svg).unwrap_err()
}

#[test]
fn what_is_more_than_plain_shapes_is_refused() {
    for inside in [
        "<script>alert(1)</script>",
        r#"<image href="https://example.com/a.png"/>"#,
        r##"<use href="#a"/>"##,
        r#"<path d="M1 1h2" onclick="go()"/>"#,
        r##"<path d="M1 1h2" fill="url(#a)"/>"##,
        r#"<path d="M1 1h2" style="fill:url(https://example.com/a)"/>"#,
    ] {
        let why = refused(inside);
        assert!(why.starts_with("can't be used: "), "{inside}: {why}");
    }
    assert!(drawing("not an image").is_err());
    let animated = [
        r#"<path d="M1 1h2"><animate attributeName="opacity" values="0;1" dur="1s"/></path>"#,
        r#"<g><animateTransform attributeName="transform" type="rotate" to="360" dur="1s"/></g>"#,
        r#"<path d="M1 1h2"><set attributeName="opacity" to="0"/></path>"#,
    ];
    for inside in animated {
        assert_eq!(
            refused(inside),
            "is animated, which an icon can't be",
            "{inside}"
        );
    }
}

#[test]
fn colours_of_its_own_are_refused() {
    for paint in [
        r##"fill="#f00""##,
        r##"stroke="#ff0000""##,
        r##"color="#f00""##,
        r#"fill="red""#,
        r#"fill="black""#,
        r#"stroke="white""#,
        r#"fill="rgb(1, 2, 3)""#,
        r#"fill="rgba(1, 2, 3, 0.5)""#,
        r#"color="red""#,
        r##"style="fill: #f00""##,
        r#"style="color: blue""#,
    ] {
        let why = refused(&format!(r#"<path d="M1 1h2" {paint}/>"#));
        assert_eq!(why, "has colours of its own, use currentColor", "{paint}");
    }
}

#[test]
fn what_rune_draws_unlike_a_browser_is_refused() {
    for value in [
        r#"fill="inherit""#,
        r#"stroke="inherit""#,
        r#"visibility="hidden""#,
        r#"visibility="collapse""#,
    ] {
        let why = refused(&format!(r#"<path d="M1 1h2" {value}/>"#));
        assert_eq!(why, format!("can't be used: {value} isn't supported"));
    }
    let styled = refused(r#"<path d="M1 1h2" style="visibility: hidden"/>"#);
    assert!(styled.contains("visibility"), "{styled}");
}

#[test]
fn what_takes_long_to_draw_is_refused() {
    let dashed = refused(r#"<path d="M1 1h2" stroke-dasharray="0 0.5"/>"#);
    assert_eq!(dashed, "has dashes, which an icon can't have");
    let shapes = r#"<path d="M1 1h2"/>"#.repeat(33);
    let commands = format!(r#"<path d="M1 1{}"/>"#, "h1".repeat(512));
    let points = format!(r#"<polyline points="{}"/>"#, "1 1 ".repeat(257));
    for inside in [shapes, commands, points] {
        assert!(refused(&inside).starts_with("can't be used: "));
    }
}

#[test]
fn one_colour_or_none_is_drawn_on_the_image_s_own_square() {
    for paint in [
        "",
        r#"fill="currentColor""#,
        r#"fill="none" stroke="currentColor""#,
        r#"fill="transparent""#,
        r#"stroke-dasharray="none""#,
        r#"display="none""#,
    ] {
        let svg = format!(r#"<svg viewBox="0 0 24 24"><path d="M1 1h2" {paint}/></svg>"#);
        let drawn = drawing(&svg).unwrap();
        assert!(drawn.starts_with(r#"<svg viewBox="0 0 24 24">"#), "{drawn}");
        assert!(!drawn.contains('#'), "{drawn}");
    }
}

#[test]
fn a_changed_icon_is_drawn_anew_and_leaves_the_module_on() {
    let folder = Folder::new("changed");
    folder.write("a.svg", &line(2));
    folder.write(FILE, &one(r#", "icon": "a.svg""#));
    let find = || crate::find(&folder.0, &Records::new()).modules[0];
    let before = find();
    folder.write("a.svg", &line(3));
    let after = find();
    assert_eq!((before.icon, after.icon), (&*drawn(2), &*drawn(3)));
    assert_eq!(before.allowed(), after.allowed());
    assert!(after.allowed().is_some());
}

#[test]
fn the_plugin_s_own_is_kept_for_its_page() {
    let folder = Folder::new("page");
    folder.write("a.svg", &line(2));
    folder.write(FILE, &one(r#", "icon": "a.svg""#));
    let found = crate::find(Path::new(&folder.0), &Records::new());
    assert_eq!(found.plugins[0].icon, Some(&*drawn(2)));
}
