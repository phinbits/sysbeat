//! Gives the Windows program its manifest.

use std::path::Path;
use std::process::Command;
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=windows.manifest");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("windows.manifest");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest.display()
        );
        return;
    }
    let folder = env::var("OUT_DIR").unwrap();
    let [script, object] = ["manifest.rc", "manifest.o"].map(|f| Path::new(&folder).join(f));
    // Resource 1 of type 24 is where Windows looks for a program's manifest.
    let path = manifest.to_str().unwrap().replace('\\', "/");
    fs::write(&script, format!("1 24 \"{path}\"\n")).unwrap();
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
