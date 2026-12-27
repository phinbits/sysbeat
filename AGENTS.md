# Sysbeat: agent guide

System monitor for macOS and Windows: live gauges in the menu bar or on the taskbar, and a popup
with charts and settings. Linux isn't supported yet.

## Layout

- `crates/core`: reads the metrics and draws the gauges to an image. No UI framework, no window code.
- `crates/taskbar`: the strip on the Windows taskbar, on plain Win32. Empty on other platforms.
- `crates/app`: the app: tray icon, popup, settings, launch at login. The only crate that may use
  [Rune](https://github.com/anomalyco/rune), the UI framework, which is still pre-release.

One thread samples (`monitor.rs`) and pushes gauges to the tray icon and the strip. The popup reads
the same history. `Module` in `core` lists what can be shown. A new module also needs a field in
`Sample`, a section in `app/src/stats.rs` and values in `app/src/scenes.rs`.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings
cargo test --workspace
```

Run both clippy lines: each compiles code the other skips. From macOS, the Windows one needs
`rustup target add x86_64-pc-windows-gnu` and `brew install mingw-w64`.

To look at the popup without opening a window, snapshot a scene from `scenes.rs`:

```sh
cargo run -p sysbeat -- --snap target/popup.png --scene busy --theme dark
```

This works in debug builds only. A release build ignores the flags and starts the real app.

## Release builds

- macOS: `scripts/bundle-macos.sh` makes `target/release/Sysbeat.app`. Launch at login only works
  from this bundle, not from the bare binary.
- Windows: `cargo build --release -p sysbeat --target x86_64-pc-windows-gnu`.

## Rules

- Never change `APP_ID` or the `Module::key` values: saved settings and the login entry depend on them.
- Redraw only when a displayed value changed. The app must stay close to idle.
- One failing metric is logged and shown as a dash. It must not stop the others.
- On Windows, don't use sysinfo for GPU or network. It adds up unlike GPU engines, and doesn't say
  which adapters are hardware, so VPN and WSL traffic would count twice.
- The popup draws on the CPU on purpose: Rune's GPU renderer tripled its memory on macOS.
- Temperatures and fan control are left out: on Windows they need a kernel driver.
- `unsafe` is for system calls only, each with a `SAFETY` comment. `crates/app` forbids it.

## Not yet tried

The Windows build has only been compiled, never run. Remove this section once it has been.
