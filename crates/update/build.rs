//! Embeds the version of this build, and into a release the certificate that updates are checked
//! with. A build of the user's own has none, so it neither looks for updates nor replaces itself.

use std::path::Path;
use std::{env, fs};

#[path = "src/version.rs"]
mod version;

const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
const END: &str = "-----END CERTIFICATE-----";

fn main() {
    // A release passes its version, which only its tag holds.
    println!("cargo:rerun-if-env-changed=APP_VERSION");
    let release = env::var("APP_VERSION").ok().filter(|v| !v.is_empty());
    let version = release
        .clone()
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap());
    // One that can't be compared would count as older than every release.
    let comparable = version::numbers(&version).is_some();
    assert!(comparable, "not a version like 1.2.3: {version}");
    println!("cargo:rustc-env=SYSBEAT_VERSION={version}");

    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let folder = root.join("release");
    let pem = folder.join("certificate.pem");
    // A path that isn't there would have the crate built anew every time.
    if folder.is_dir() {
        println!("cargo:rerun-if-changed={}", folder.display());
    } else {
        println!("cargo:rerun-if-changed=build.rs");
    }
    let der = match release.map(|_| fs::read_to_string(&pem)) {
        None => Vec::new(),
        Some(Ok(text)) => decode(&text).expect("release/certificate.pem isn't a certificate"),
        Some(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Some(Err(error)) => panic!("release/certificate.pem: {error}"),
    };
    let out = env::var("OUT_DIR").unwrap();
    fs::write(Path::new(&out).join("certificate.der"), der).unwrap();
}

/// The bytes of the first certificate in a PEM file.
fn decode(pem: &str) -> Option<Vec<u8>> {
    let body = pem.split_once(BEGIN)?.1.split_once(END)?.0;
    let (mut bytes, mut bits, mut count) = (Vec::new(), 0u32, 0);
    for c in body
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        let six = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(six);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    (!bytes.is_empty()).then_some(bytes)
}
