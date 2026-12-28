# Sysbeat: agent guide

System monitor for macOS and Windows: live gauges in the menu bar, on the taskbar or in a floating
widget, and a popup with charts and settings. Linux isn't supported yet.

## Layout

- `crates/core`: what a module is, the built-in ones, and drawing gauges to an image. No UI
  framework, no window code.
- `crates/plugins`: modules that a command of the user's own measures. No UI framework either, only
  Rune's JSON parser.
- `crates/taskbar`: the strip on the Windows taskbar, on plain Win32, and on macOS the check whether
  the menu bar has room for the item. On both, whether the user is away.
  From Rune only its Objective-C bindings. Empty on other platforms.
- `crates/app`: the app: tray icon, popup, settings, launch at login. The only crate that may use
  [Rune](https://github.com/anomalyco/rune), the UI framework, which is still pre-release.

One thread samples (`worker.rs`) and pushes gauges to `surfaces.rs`, which shows them where the user
chose: the tray icon and the strip, or the floating widget (`widget.rs`). It shares what it read
with the popup through `monitor.rs`.

## Modules

A module is one file in `crates/core/src/modules/` and a line in `modules.rs`. It has:

- An `Info`: a constant description with its name and icon, the parts its gauge can have, its own
  switches (`toggles`), alert limits, and how the overview draws it. The settings pages, the overview, the
  panel, gauges and alerts all work from that. None of them may ask which module it is: when one
  needs something special, describe it in `Info`.
- A `Meter`, which measures. It is started when something first needs the module and dropped 30
  seconds after nothing does.

`Need::of` in `monitor.rs` decides what a module is read for: a gauge in sight, an alert, the open
popup, or "Read: Always". While the screen is locked or the displays are off (`away.rs`), only the
last counts, so there are no alerts either. Without a need it isn't read, and without any the thread sleeps for good.
Keep it so: new work goes behind a need. What costs more goes further in: `Ask::full` is for what
only the overview shows, `details` for what only the open panel does, and a toggle for what not
everyone wants.

## Profiles

`profiles.rs` holds the normal settings and the user's profiles. A profile stores only the named values
(`saved.rs`) that differ, so it follows the normal settings in all else. The first whose condition
holds is active, unless the user picked one. The popup owns all of it, and gives the monitor and the
worker the active settings only: neither knows about profiles.

- A new setting goes into `write` or `values` and into `read` or `with`. Then the file and profiles
  have it.
- A new condition is a `When`, and what it depends on goes into `Facts` and `Watch`. The worker looks
  that up every 5 seconds, only while a profile needs it, and never while the user is away.

## Outside plugins

README.md has the format, which is public: its keys must keep their meaning.

- Put nothing but settings into the settings folder, `dev.sysbeat.app`: with a folder inside, macOS takes
  it for an app and refuses every write.
- Outside modules are off until the user turns them on, on the page that shows the whole command. Never
  run one before that: it has all the user's rights.
- What is saved as "enabled" is the command itself, so a changed one is off again. How `manifest.rs`
  spells it (`display`) must therefore not change either.
- The command only runs while its module is needed. When it ends or isn't needed any more, all it
  started is killed without a warning (`process.rs`): its process group, or on Windows its job.
- Its output is untrusted: `output.rs` checks and cuts it.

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

GitHub runs the same checks on macOS and Windows for every push (`.github/workflows/ci.yml`), then starts
the Windows build for a moment. A run started by hand (`gh workflow run ci.yml`) does so with a release
build and keeps `sysbeat.exe` for a week. The Rust version is pinned there, as a new one may bring new
lints.

## Release builds

- macOS: `scripts/bundle-macos.sh` makes `target/release/Sysbeat.app`. Launch at login only works
  from this bundle, not from the bare binary.
- Windows: `cargo build --release -p sysbeat --target x86_64-pc-windows-gnu`. `build.rs` adds the
  icon and the manifest, without which Windows refuses the taskbar strip.
- The icon is drawn in `crates/app/icon/`. After a change, make both icon files again by hand:
  - `sysbeat.icns`: `icon-16.svg` for 16 pt (16 and 32 px), `icon.svg` for the rest.
  - `sysbeat.ico`: `icon-16.svg` up to 24 px, `icon.svg` from 32 px. Set the `viewBox` of both to
    `42 42 428 428` first, as Windows icons have less margin.

## Rules

- Never change `APP_ID`, or the keys of modules, toggles, `Part`, `Place`, `When`, `BarWidth`,
  `Backing` and `Corners`: saved settings and the login entry depend on them.
- Redraw only when a displayed value changed. The app must stay close to idle: with nothing shown it
  uses no CPU at all.
- One failing metric is logged and shown as a dash. It must not stop the others.
- On Windows, don't use sysinfo for GPU or traffic. It adds up unlike GPU engines, and doesn't say
  which adapters are hardware, so VPN and WSL traffic would count twice.
- On macOS, list processes with `ps`, not sysinfo, which can't see those of other users.
- The app contacts two outside servers: one tells the public IP, the other's answer time is the
  latency. Both only while the network panel is open, and each has a switch. Never add a request that
  runs in the background.
- The tray icon stays in every mode: without it, Settings and Quit could be out of reach. It has no
  menu: a right-click opens the overview, and Quit is at the end of the settings.
- macOS doesn't say that it hid the menu bar item. `menu_bar` looks at the item's window. It also
  tells when the whole menu bar is hidden, as in full screen, and gauges then aren't read.
- Gauge columns are as wide as usual values need; a rare "100%" shrinks to fit. Keep the item
  narrow: macOS hides all of it when it doesn't fit beside the notch.
- Don't ask for free disk space more than every 30 seconds: on macOS that wakes a cleanup daemon.
  And list the disks anew for it, as macOS never changes its answer about a disk already listed.
- There is one `GaugeRenderer`, as each holds a font of several megabytes.
- On macOS every display counts pixels in its own scale, so theirs overlap. Move windows with
  `placement::move_to`, which uses points.
- A page's `height` must match its layout: the window is placed by it before it opens. A test checks
  every scene.
- Every page below the overview has its way back at the top left, named after the page it leads to
  (`top.rs`). Changes apply at once, so there is no "Done".
- Icons mark modules, and the gear leads to settings. Nothing else gets one, or none stands out.
- The popup draws on the CPU on purpose: Rune's GPU renderer tripled its memory on macOS.
- Temperatures and fan control are left out: on Windows they need a kernel driver.
- `unsafe` is for system calls only, each with a `SAFETY` comment. `crates/app` forbids it.

## Not yet tried

On Windows, only the tests and a 15-second start have run, both on GitHub. Nobody has seen the strip,
the tray icon or the popup there. Remove this section once someone has.
