//! Gives the Windows program its manifest and icon.

use std::path::Path;
use std::process::Command;
use std::{env, fs};

const MANIFEST: &str = "windows.manifest";
const ICON: &str = "icon/sysbeat.ico";

fn main() {
    println!("cargo:rerun-if-changed={MANIFEST}");
    println!("cargo:rerun-if-changed={ICON}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let source = env::var("CARGO_MANIFEST_DIR").unwrap();
    let [manifest, icon] = [MANIFEST, ICON].map(|f| Path::new(&source).join(f));
    let out = env::var("OUT_DIR").unwrap();
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        link_msvc(&manifest, &icon, Path::new(&out));
    } else {
        link_gnu(&manifest, &icon, Path::new(&out));
    }
}

/// Microsoft's linker takes a manifest and compiled resources, but its resource compiler isn't in
/// the PATH. So the icon is compiled here.
fn link_msvc(manifest: &Path, icon: &Path, out: &Path) {
    let resources = out.join("icon.res");
    fs::write(&resources, compile_icon(&fs::read(icon).unwrap())).unwrap();
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
        manifest.display()
    );
    println!("cargo:rustc-link-arg-bins={}", resources.display());
}

fn link_gnu(manifest: &Path, icon: &Path, out: &Path) {
    let [script, object] = ["windows.rc", "windows.o"].map(|f| out.join(f));
    let [manifest, icon] = [manifest, icon].map(|p| p.to_str().unwrap().replace('\\', "/"));
    // Resource 1 of type 24 is where Windows looks for a program's manifest.
    let resources = format!("1 24 \"{manifest}\"\n1 ICON \"{icon}\"\n");
    fs::write(&script, resources).unwrap();
    let windres = if cfg!(windows) {
        "windres"
    } else {
        "x86_64-w64-mingw32-windres"
    };
    let made = Command::new(windres)
        .arg(&script)
        .arg(&object)
        .status()
        .unwrap_or_else(|error| panic!("{windres}, which comes with mingw-w64: {error}"));
    assert!(made.success(), "{windres}: {made}");
    println!("cargo:rustc-link-arg-bins={}", object.display());
}

/// Turns an .ico file into a .res file: each image is a resource, and a group lists them.
fn compile_icon(ico: &[u8]) -> Vec<u8> {
    const IMAGE: u16 = 3;
    const GROUP: u16 = 14;
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = ico[..6].to_vec();
    // An empty resource marks the format.
    let mut res = resource(0, 0, &[]);
    for id in 1..=count {
        let entry = &ico[6 + 16 * usize::from(id - 1)..][..16];
        let [size, start] =
            [8, 12].map(|at| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize);
        res.extend(resource(IMAGE, id, &ico[start..start + size]));
        // Like in the file, but with the image's id for its position.
        group.extend(&entry[..12]);
        group.extend(id.to_le_bytes());
    }
    res.extend(resource(GROUP, 1, &group));
    res
}

/// A RESOURCEHEADER with a number for its type and name, then the data.
fn resource(kind: u16, id: u16, data: &[u8]) -> Vec<u8> {
    const HEADER: u32 = 32;
    let mut bytes = Vec::new();
    bytes.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
    bytes.extend(HEADER.to_le_bytes());
    for number in [kind, id] {
        bytes.extend([0xff, 0xff]);
        bytes.extend(number.to_le_bytes());
    }
    // Versions, flags and language: none.
    bytes.resize(HEADER as usize, 0);
    bytes.extend(data);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}
