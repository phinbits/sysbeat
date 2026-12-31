//! Gives the Windows program its manifest, icon and version.

use std::path::Path;
use std::process::Command;
use std::{env, fs};

#[path = "src/ico.rs"]
mod ico;
#[path = "../update/src/version.rs"]
mod version;

const MANIFEST: &str = "windows.manifest";
const ICON: &str = "icon/sysbeat.ico";

fn main() {
    println!("cargo:rerun-if-changed={MANIFEST}");
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-env-changed=APP_VERSION");
    // A release passes its version, which only its tag holds, to this and to
    // `crates/update/build.rs`. A wrong one stops the build, for Windows or not.
    let release = env::var("APP_VERSION").ok().filter(|v| !v.is_empty());
    if let Some(version) = &release {
        assert!(
            version::numbers(version).is_some(),
            "APP_VERSION is a version like 1.2.3, not {version}"
        );
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let source = env::var("CARGO_MANIFEST_DIR").unwrap();
    let [manifest, icon] = [MANIFEST, ICON].map(|f| Path::new(&source).join(f));
    let out = env::var("OUT_DIR").unwrap();
    let version = release.unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap());
    let version = version_info(&version);
    let parts = (manifest.as_path(), icon.as_path());
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        link_msvc(parts, &version, Path::new(&out));
    } else {
        link_gnu(parts, &version, Path::new(&out));
    }
}

/// Microsoft's linker takes a manifest and compiled resources, but its resource compiler isn't in
/// the PATH. So the resources are compiled here.
fn link_msvc((manifest, icon): (&Path, &Path), version: &[u8], out: &Path) {
    let resources = out.join("icon.res");
    let mut compiled = compile_icon(&fs::read(icon).unwrap());
    compiled.extend(resource(16, 1, version));
    fs::write(&resources, compiled).unwrap();
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
        manifest.display()
    );
    println!("cargo:rustc-link-arg-bins={}", resources.display());
}

fn link_gnu((manifest, icon): (&Path, &Path), version: &[u8], out: &Path) {
    let [script, object, info] = ["windows.rc", "windows.o", "version.bin"].map(|f| out.join(f));
    fs::write(&info, version).unwrap();
    let [manifest, icon, info] =
        [manifest, icon, &info].map(|p| p.to_str().unwrap().replace('\\', "/"));
    // Resource 1 of type 24 is where Windows looks for a program's manifest, of type 16 for its
    // version.
    let resources = format!("1 24 \"{manifest}\"\n1 ICON \"{icon}\"\n1 16 \"{info}\"\n");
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

/// What Windows shows about the file under its details: a VS_VERSIONINFO.
fn version_info(version: &str) -> Vec<u8> {
    // Each has 16 bits here.
    let [major, minor, patch] = version::numbers(version)
        .map(|three| three.map(|n| u16::try_from(n).ok()))
        .and_then(|[a, b, c]| Some([a?, b?, c?]))
        .unwrap_or_else(|| panic!("not a version like 1.2.3: {version}"))
        .map(u32::from);
    let [high, low] = [major << 16 | minor, patch << 16];
    // VS_FIXEDFILEINFO: its mark and layout, the file's and the product's version, no flags, made
    // for 32-bit Windows and later, an application, no date.
    let fixed = [
        0xFEEF_04BD,
        0x0001_0000,
        high,
        low,
        high,
        low,
        0x3F,
        0,
        0x0004_0004,
        1,
        0,
        0,
        0,
    ];
    let fixed: Vec<u8> = fixed.into_iter().flat_map(u32::to_le_bytes).collect();
    let strings = [
        ("FileDescription", "Sysbeat"),
        ("FileVersion", version),
        ("ProductName", "Sysbeat"),
        ("ProductVersion", version),
    ]
    .map(|(name, value)| entry(name, (true, &wide(value)), &[]));
    // US English in Unicode.
    let table = entry("040904B0", (true, &[]), &strings);
    let language = entry("Translation", (false, &[0x09, 0x04, 0xB0, 0x04]), &[]);
    let children = [
        entry("StringFileInfo", (true, &[]), &[table]),
        entry("VarFileInfo", (true, &[]), &[language]),
    ];
    entry("VS_VERSION_INFO", (false, &fixed), &children)
}

/// One part of it: lengths, whether it is text, its name, its value and the parts inside, each
/// starting at a multiple of 4 bytes. The length of a text counts characters, else bytes.
fn entry(name: &str, (text, value): (bool, &[u8]), children: &[Vec<u8>]) -> Vec<u8> {
    let length = if text { value.len() / 2 } else { value.len() };
    let mut bytes = vec![0; 2];
    for number in [u16::try_from(length).unwrap(), u16::from(text)] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend(wide(name));
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes.extend(value);
    for child in children {
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes.extend(child);
    }
    let size = u16::try_from(bytes.len()).unwrap();
    bytes[..2].copy_from_slice(&size.to_le_bytes());
    bytes
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Turns an .ico file into a .res file: each image is a resource, and a group lists them.
fn compile_icon(ico: &[u8]) -> Vec<u8> {
    const IMAGE: u16 = 3;
    const GROUP: u16 = 14;
    let mut group = ico[..6].to_vec();
    // An empty resource marks the format.
    let mut res = resource(0, 0, &[]);
    for (id, (entry, image)) in (1..).zip(ico::images(ico)) {
        res.extend(resource(IMAGE, id, image));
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
