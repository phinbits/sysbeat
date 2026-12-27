use std::fmt;

use ab_glyph::{FontVec, VariableFont};

/// The OS interface font, in order of preference.
#[cfg(target_os = "macos")]
const CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
];
#[cfg(windows)]
const CANDIDATES: &[&str] = &["segoeuib.ttf", "segoeui.ttf", "arial.ttf"];
#[cfg(not(any(target_os = "macos", windows)))]
const CANDIDATES: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
];

#[derive(Debug)]
pub struct FontError(Vec<String>);

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "no usable system font: {}", self.0.join("; "))
    }
}

impl std::error::Error for FontError {}

pub(crate) fn system_font() -> Result<FontVec, FontError> {
    let mut failures = Vec::new();
    for name in CANDIDATES {
        let path = locate(name);
        let loaded = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|data| FontVec::try_from_vec_and_index(data, 0).map_err(|e| e.to_string()));
        match loaded {
            Ok(mut font) => {
                // San Francisco's shapes for small text, and heavier than Regular because macOS
                // tints menu bar images a little grey. Other fonts lack these axes.
                font.set_variation(b"opsz", 17.0);
                font.set_variation(b"wght", 590.0);
                return Ok(font);
            }
            Err(reason) => failures.push(format!("{}: {reason}", path.display())),
        }
    }
    Err(FontError(failures))
}

#[cfg(windows)]
fn locate(name: &str) -> std::path::PathBuf {
    let windir = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
    std::path::Path::new(&windir).join("Fonts").join(name)
}

#[cfg(not(windows))]
fn locate(name: &str) -> std::path::PathBuf {
    name.into()
}
