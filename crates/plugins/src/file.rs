//! Reading a file of a plugin, where anything may be by that name.

use std::io::Read;
use std::path::Path;

/// The text in `file`, of at most `most` bytes. What is wrong with it is said about `name`.
pub fn text(file: &Path, name: &str, most: usize) -> Result<String, String> {
    let cant = |error: std::io::Error| format!("{name}: {error}");
    // Before it is opened, as a pipe would then wait for good.
    if !file.metadata().map_err(cant)?.is_file() {
        return Err(format!("{name} isn't a file"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .and_then(|file| file.take(most as u64 + 1).read_to_end(&mut bytes))
        .map_err(cant)?;
    if bytes.len() > most {
        return Err(format!("{name} is over {} KiB", most / 1024));
    }
    String::from_utf8(bytes).map_err(|_| format!("{name} isn't text"))
}
