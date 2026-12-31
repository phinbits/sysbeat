# Sysbeat: agent guide

A light system monitor for macOS and Windows, in Rust: gauges in the menu bar, on the taskbar or
floating, and a popup with charts and settings. Linux isn't supported yet.

[docs/development.md](docs/development.md) is the longer guide: layout, modules, gauges, settings
pages, profiles, plugins, updates, releases and more rules. Read the matching part before you change
that part.

## Toolchain

Rust 1.101. It runs on macOS 13 or later, and on Windows.

## Commands

```sh
cargo build -p sysbeat
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings
cargo test --workspace
cargo run -p sysbeat -- --snap target/popup.png --scene busy --theme dark
```

Run both clippy lines, as each compiles code the other skips. From macOS, the Windows one needs
`rustup target add x86_64-pc-windows-gnu` and `brew install mingw-w64`. The last line draws the popup
into an image without opening a window, in debug builds only.

## Rules that are easy to miss

- Saved settings depend on `APP_ID`, the keys of modules and of the gauge enums, and the ids of the
  bundled plugins' bars. Never change them.
- Installed versions depend on the form of `update.txt`, the release file names, the bundle id and
  `sysbeat version`. Never change them.
- A new setting goes into `write` or `values` and into `read` or `with`, so that the file and profiles
  have it.
- The app stays close to idle: new work goes behind a need, and only a changed value is redrawn.
- Add no network request that runs without a press, beside the two kinds under "Rules" in
  `docs/development.md`, and no timer for one.
- Never run an outside plugin's command before the user has allowed it. What it says is untrusted.
- The plugin format is public: its keys keep their meaning. With a change of it, look at
  `skills/sysbeat-plugin/SKILL.md` too.
- Only `crates/app` may use Rune, but for its JSON parser and SVG filter in `crates/plugins` and its
  Objective-C bindings in `crates/taskbar`. `unsafe` is for system calls only, each with a `SAFETY` comment.
