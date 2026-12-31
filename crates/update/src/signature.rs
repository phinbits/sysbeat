//! Whether a signature is the certificate's: RSA PKCS#1 v1.5 with SHA-256, checked by the system.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub use macos::{fingerprint, fits};
#[cfg(windows)]
pub use windows::fits;

/// Sysbeat doesn't run elsewhere.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn fits(_certificate: &[u8], _message: &[u8], _signature: &[u8]) -> bool {
    false
}
