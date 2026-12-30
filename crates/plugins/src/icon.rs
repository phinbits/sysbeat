//! The optional `icon` key: an SVG file of the plugin, drawn in the theme's one colour. The file is a
//! stranger's, so only what Rune's filter makes of it goes on to be drawn.

use std::path::Path;

use rune_core::svg_sanitize::{SvgDiagnostic, SvgDiagnosticKind, SvgLimits, sanitize_svg};
use rune_json::Value;

use crate::added::{is_safe, no_link_to};
use crate::text::shown;
use crate::{based_on, bundled, file};

pub const KEY: &str = "icon";
/// The app stays idle, so nothing in an icon moves. The other limits bound the time that drawing one
/// takes on the thread of the popup, also for a module that is off: under 0.1 s for the slowest known.
/// Rune's own allow seconds, most of them for dashes.
const LIMITS: SvgLimits = SvgLimits {
    max_svg_bytes: 16 * 1024,
    max_shapes: 32,
    max_path_commands: 512,
    max_points_numbers: 512,
    max_dash_entries: 0,
    max_animations: 0,
    ..SvgLimits::DEFAULT_ICON
};
/// What the filter takes, but Rune draws unlike a browser.
const NOT_DRAWN: [&str; 4] = [
    r#"fill="inherit""#,
    r#"stroke="inherit""#,
    r#"visibility="hidden""#,
    r#"visibility="collapse""#,
];
/// Of what the filter says, which may quote the file.
const SAID: usize = 120;

/// The icon of a module or of a whole plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    /// The file, or whose it is, as `check` says it.
    pub from: String,
    /// A whole `<svg>` with its `viewBox`.
    pub drawing: String,
}

/// A module's: its own, else that of the bundled plugin it is based on. `json` is what its file
/// says, before [`based_on`] completes it.
pub fn of(folder: &Path, json: &Value) -> Result<Option<Icon>, String> {
    if let Some(own) = own(folder, json)? {
        return Ok(Some(own));
    }
    let base = json.get(based_on::KEY).and_then(Value::as_str);
    base.map_or(Ok(None), bundled::icon)
}

/// The one that `json` names itself.
pub fn own(folder: &Path, json: &Value) -> Result<Option<Icon>, String> {
    let Some(value) = json.get(KEY) else {
        return Ok(None);
    };
    let path = value.as_str();
    let is_svg = |path: &&str| path.to_ascii_lowercase().ends_with(".svg");
    let path = path.filter(is_svg).filter(|path| is_safe(path));
    let path = path.ok_or("icon isn't the path of an .svg file in the plugin's folder")?;
    let drawing = drawing(&read(folder, path)?).map_err(|why| format!("{path} {why}"))?;
    Ok(Some(Icon {
        from: path.to_owned(),
        drawing,
    }))
}

/// Follows no link in the plugin's folder, and reads no more than the filter takes.
fn read(folder: &Path, path: &str) -> Result<String, String> {
    if !no_link_to(folder, path) {
        return Err(format!("{path} is in a folder that is missing or a link"));
    }
    let file = folder.join(path);
    if file.is_symlink() {
        return Err(format!("{path} is a link"));
    }
    file::text(&file, path, LIMITS.max_svg_bytes)
}

/// What an SVG image is drawn as, or why it can't be an icon, to follow its name.
pub fn drawing(svg: &str) -> Result<String, String> {
    let svg = sanitize_svg(svg, &LIMITS).map_err(|why| refused(&why))?;
    // The filter writes every colour as "#…". Its `is_color` misses that of a `color` attribute.
    if svg.body.contains("=\"#") {
        return Err(OWN_COLOURS.to_owned());
    }
    if let Some(value) = NOT_DRAWN.iter().find(|value| svg.body.contains(**value)) {
        return Err(format!("can't be used: {value} isn't supported"));
    }
    let (view, body) = (svg.view, svg.body);
    Ok(format!(r#"<svg viewBox="0 0 {view} {view}">{body}</svg>"#))
}

const OWN_COLOURS: &str = "has colours of its own, use currentColor";

fn refused(why: &SvgDiagnostic) -> String {
    let element = why.element.as_deref().unwrap_or_default();
    if matches!(element, "animate" | "animateTransform" | "set") {
        return "is animated, which an icon can't be".to_owned();
    }
    if why.attribute.as_deref() == Some("stroke-dasharray") {
        return "has dashes, which an icon can't have".to_owned();
    }
    let paint = matches!(why.attribute.as_deref(), Some("fill" | "stroke" | "color"));
    if paint && why.kind == SvgDiagnosticKind::InvalidValue {
        return OWN_COLOURS.to_owned();
    }
    format!("can't be used: {}", shown(&why.message, SAID))
}
