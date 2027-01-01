# Development

For whoever changes the code. [AGENTS.md](../AGENTS.md) has the short version.

## Layout

- `crates/core`: what a module is, the built-in ones, and drawing gauges to an image. No UI
  framework, no window code.
- `crates/plugins`: modules that a command measures: the user's own, and the bundled ones. No UI
  framework either, and from Rune only its JSON parser and SVG filter.
- `plugins/`: the `sysbeat.json` and `icon.svg` of each bundled plugin, embedded into the app.
- `skills/sysbeat-plugin/`: the agent skill for writing plugins. Its `references/format.md` is the
  one description of the plugin format.
- `crates/taskbar`: the strip on the Windows taskbar, on plain Win32, and on macOS the check whether
  the menu bar has room for the item. On both, whether the user is away.
  From Rune only its Objective-C bindings. Empty on other platforms.
- `crates/update`: looks for a newer release and puts it in place of the running app. No UI framework.
- `docs/`: the pages behind README.md, a short front page: AI usage, settings, plugins, network
  requests and this guide.
- `crates/app`: the app: tray icon, popup, settings, launch at login. The only crate that may use
  [Rune](https://github.com/anomalyco/rune), the UI framework, which is still pre-release.

One thread samples (`worker.rs`) and pushes gauges to `surfaces.rs`, which shows them where the user
chose: the menu bar item or the taskbar strip, or the floating widget (`widget.rs`). It shares what it read
with the popup through `monitor.rs`.

## Modules

A module is one file in `crates/core/src/modules/` and a line in `modules.rs`. It has:

- An `Info`: a constant description with its name and icon, the parts its gauge can have, its own
  switches (`toggles`), the bars a plugin reports (`bars`) and its own `options`, how often a plugin
  runs (`every`) and how often it may (`shortest`), alert limits, and how the overview draws it. The
  settings pages, the overview, the panel, gauges and alerts all work from that. None of them may ask
  which module it is: when one needs something special, describe it in `Info`.
- A `Meter`, which measures. It is started when something first needs the module, told to `rest` when
  nothing does, and dropped 30 seconds later.

`Need::of` in `monitor.rs` decides what a module is read for: a gauge in sight, an alert, the open
popup, or "Read: Always". While the screen is locked or the displays are off (`away.rs`), only the
last counts, so there are no alerts either. Without a need it isn't read, and without any the thread sleeps for good.
Keep it so: new work goes behind a need. What costs more goes further in: `Ask::full` is for what
only the overview shows, `details` for what only the open panel does, and a toggle for what not
everyone wants.

## Gauges

`gauge.rs` says what a gauge shows, `layout.rs` where its parts are, `render.rs` and `graphs.rs` draw them, and
`style.rs` what it looks like. Widths come from the settings and the module, never from a reading.
`layout.rs` knows no font, so it estimates the width of a label of the user's own.

- There is one default `Style`. A gauge's `Own` (`own.rs`) holds only what the user changed for it: parts
  (which are on and their order, one setting), label position, color, width and corners. `None` follows
  the default, so set it through `Settings::restyle`, which drops what equals what would be followed.
- The box and `limits` are about neighbours, so only the default has them. A `Preset` sets the default's
  parts, label position and box, nothing else.
- A plugin's suggestion (`colors`, a bar's `text`) is part of what a gauge follows, not a change of the
  user's.
- The default's levels are for what rises. For a module that matters when it falls they are turned round
  (`Coloring::mirrored`). A list of a gauge's own or a plugin's stays as written.
- One module is read, listed and run as one, but each of its bars is a gauge with its own `Face`:
  shown, label, style, alert levels. A gauge is named by its module and slot. A module without bars has slot 0.
- A module with bars keeps its reading as reported. `Module::limit` and `History::limit` take one bar's
  from it where it is shown or alerted on. So a change needs no new run, and `uses` gets it as reported.

## Settings pages

The main settings page lists the built-in modules and only the plugins that are on
(`Settings::listed`), so that it stays short. All plugins are on the Plugins page (`plugins_page.rs`).
Moving a row moves it next to the rows in sight, and those hidden keep their place among the others.
A plugin that was added by link or has a list file is one row there, and leads to its own page
(`plugin_page.rs`). Where it is from, its version, "Update" and "Remove" are only on that one.
Keep the main page lean: a new setting goes onto the page it belongs to, not a new row there. How a
gauge looks goes onto the style pages, which share their rows (`style_rows.rs`, `color_row.rs`). What a
module or limit does goes onto its own page. A number of the user's own is typed into the one small
field (`typed.rs`), which takes the place of what it sets, so that no page gets longer. A level can be
turned on beside others, and `Alerts` tells each once: turning one on or off repeats nothing while
the gauge is read.

## Profiles

`profiles.rs` holds the normal settings and the user's profiles. A profile stores only the named values
(`saved.rs`) that differ, so it follows the normal settings in all else. The first whose condition
holds is active, unless the user picked one. The popup owns all of it, and gives the monitor and the
worker the active settings only: neither knows about profiles.

- A new setting goes into `write` or `values` and into `read` or `with`. Then the file and profiles
  have it.
- A gauge's own value is `null` in `values` while it follows the default, so that a profile can say so
  where the normal settings have a value. The file leaves it out.
- Keys: the default style has `default_parts`, `default_color`, `limits`, `part_order`,
  `label_position` and `bar_width`, `bar_box`, `bar_corners`. A gauge's are after `<module>_`, or
  `<module>:<bar>_` for one bar: `gauge_parts` (every part, with `-` before one that is off or that the
  module lacks), `label_position`,
  `color`, `bar_width`, `bar_corners`, `label`, `alert_percent`, `gauge`. A module with bars has
  `<module>_bars`, their order with `-` before a hidden one, instead of `gauge`. `<module>_check_seconds`
  is a plugin's chosen interval. An option's value is `<module>:option:<id>`.
- `alert_percent` is 0 for no level, a number for one and a list for several, at most as many as the
  row has chips for (`OWN_LEVELS`).
- No two of these names may ever be the same, whatever ids a plugin has: else a value picked for one
  could be the command that turns another on. Ids have no colon, so a new kind of name needs its own form.
- A plugin can't share profiles yet: `profiles` in its file is reserved, and `check` says so. Once it can,
  a profile from a plugin must never turn on a module that the user hasn't allowed.
- Beside the profiles, the file has `added_plugins`, where each plugin added by link is from with its
  version and hashes, and `allowed_plugins`, what the user allowed last of each outside module
  (`catalog.rs`). Neither is part of a profile.
- `style_version` tells a file apart from one before the default style, which `migrate.rs` converts. The
  result is in use at once, also when it can't be saved. The backup of the old values leaves the file last,
  once a save had all of it (`profiles/store.rs`).
- A new condition is a `When`, and what it depends on goes into `Facts` and `Watch`. The worker looks
  that up every 5 seconds, only while a profile needs it, and never while the user is away.

## Plugins

`skills/sysbeat-plugin/references/format.md` has the format, which is public: its keys must keep their
meaning. The skill ships with it, so look at `SKILL.md` with every change of the format, of `check` or of
where the app keeps plugins. README.md only introduces plugins, and `docs/plugins.md` says how to use
them. Both link there.

- Put nothing but settings into the settings folder, `com.phinbits.sysbeat`.
- Outside modules are off until the user turns them on, on the page that asks (`consent_page.rs`). It shows
  the whole command above its button. Never run one before that: it has all the user's rights. Every
  switch goes through `Popup::flip`, which opens that page unless this very version was allowed before.
  Bundled ones turn on at once, as their command is the app itself. One in the user's folder, also what
  "Customize" makes, is an outside one.
- What is saved as "enabled" is what was allowed (`Module::allowed`), so a changed one is off again: the
  command, and for a plugin added by link also its version and files (`Added::stamp`). How `manifest.rs`
  spells the command (`display`) must therefore not change either.
- A file has one module, or `modules` and `styles` (`contents.rs`). An entry of `modules` has the key
  `plugin.<folder>.<id>`, as one of `instances` has.
- A style (`styles.rs`) is only values that the settings file knows too. Picking one copies them, and
  nothing leads back to the plugin.
- A run starts only while its module is needed. One that is going then has until the meter is dropped,
  so that it can end and be remembered. When it ends or the meter is dropped, all it started is killed
  without a warning (`process.rs`): its process group, or on Windows its job.
- What it says and its `sysbeat.json` are untrusted: every text to show goes through `text.rs`,
  `output.rs` checks the output, and `declared.rs` checks `bars` and `options`.
- Options reach a command only as `SYSBEAT_OPTION_<ID>` variables with declared values (`runner/schedule.rs`),
  never in its command line, which is what the user allowed.
- What a command that ended said is kept (`recent.rs`), so that a new meter keeps to the interval.
  The app's own usage commands are the same from any folder, unless the account is a relative path.
  After a change of options only `usage::shortest` still holds.
- A command starts only once the meter is configured with its options and interval. The user can't make
  the interval shorter than `Manifest::shortest`: the manifest's, or `usage::shortest` for the app's own
  usage commands. A change alone runs nothing early.
- `uses` (`uses.rs`, `worker/hand.rs`) hands a command other modules' latest readings, kept in memory only.
  It never turns a module on (`Need::all`), and a plugin that has it can't be used, so there are no loops.
- Each of `instances` is a module with its own key, `plugin.<folder>.<id>`, and its own command.
- An icon (`icon.rs`) is a stranger's SVG: only what Rune's filter makes of it may reach Rune. Its
  `LIMITS` bound how long one takes to draw, so measure the slowest one before raising any. `based_on`
  copies no file, so bundled icons are embedded in `bundled.rs`. The app keeps drawings by what they draw.
- `based_on` (`based_on.rs`) completes a `sysbeat.json` with a bundled plugin's top-level keys. The result
  is an outside plugin like any other. Only bundled ones can be named, so there are no chains.
- `sysbeat check <folder>` (`check.rs`) is for whoever writes a plugin. `main` enters it before anything
  of the app. It reads with the app's own code, runs each command once and reads no settings. A new key
  goes into its list of known ones too (`check/keys.rs`). On unix it catches SIGINT, SIGTERM and SIGHUP
  to stop the running command (`process.rs`), unless they were set to be ignored. The app and
  `sysbeat usage` catch none.

## Plugins from GitHub

`crates/plugins/src/added.rs` downloads them, and `downloads.rs` in the app puts them into place. The repo
is a stranger's, so all of it is untrusted.

- `Link` takes a link apart and checks each piece. Every address is built from those pieces, and reaches
  `curl` on its standard input. Nothing from outside is ever an argument, and only HTTPS is followed.
- The list of files is checked before anything is downloaded: names (`paths.rs`), sizes, no symlinks, no
  submodules, nothing that Windows acts on when it shows the folder. Files are downloaded under numbers
  and get their names in a folder of the app's own.
- A download goes into `incoming` beside the plugins folder, never into it. It is read there with the
  app's own code, and moved only when it is good. What a crash leaves there goes at the next start.
- A link's name is looked up as a tag, then as a branch. A commit counts only as part of the default
  branch (`own_commit`), because GitHub serves the commits of all forks under the repo's own address.
- A name can go to another owner, so the record has GitHub's id of the repo (`repo_id`), and an update
  from another one is refused. A record without an id gets it with the next update.
- An update replaces only downloaded files, and puts the old ones back if one can't be replaced
  (`swap.rs`). Meanwhile they are in `<name>-old-<number>` beside the plugins folder. What can't go
  back, or is there after a crash, stays there as the only copy. `Monitor::take_away` first waits until nothing of
  the old version runs.
- Where a plugin is from stays in the app's settings. A file in its folder could claim anything.

## Updates

`crates/update` looks and installs, `updates.rs` in the app says when and `update_page.rs` shows it.

- Only a release build has updates: the certificate is embedded when `APP_VERSION` is set and
  `release/certificate.pem` is there. Any other build has no page, no row and no request.
- A release has `update.txt`, the list of its files, and its signature by that certificate. The form of the
  list, the names of the files and the bundle id can't change, as installed versions expect them.
- Nothing is offered unless the signature fits, and nothing is installed unless the file has the signed size
  and hash, on macOS also the certificate's code signature.
- The old app is only moved, so that it can go back. On macOS the two change places in one step. The new
  one removes it once the old process has ended.
- One install or tidy at a time, held by a lock file, as macOS can start a second copy.
- A new app is run before it takes the old one's place: `sysbeat version` prints the version and ends,
  without a window or settings. Installed versions expect that, and on macOS
  `LSMinimumSystemVersion` in the `Info.plist`. The old app goes only once the new one has started.
- The switch, the time of the last look and the version it found are beside the settings, so that no
  profile has them. Only the version is kept: an install reads and checks the list again.

## Bundled plugins

The usage modules are plugins in the public format (`bundled.rs`). Their program `sysbeat` is the app
itself in its helper mode, `sysbeat usage <tool> [account]` (`usage.rs`), which `main` enters before
anything of the app. It prints one line and ends. The line of a failed check has `failed`, by which
`recent.rs` knows when to ask again. That key isn't part of the format: from any other command it is
ignored.

"Customize" on their page makes a plugin of the user's own that only says `based_on`, so their names,
like their bars' ids, must not change.

- One is listed only when its tool is found. `tools.rs` has the one list of folders looked in beside
  `PATH`.
- A helper starts no process group or job of its own for a tool, so stopping the helper stops all.
- Never send a model prompt, and never put a key in a command line, output or log.
- A limit gets a bar id only if it is known, and keeps it when the tool's wording changes.
- A tool runs with a deadline, bounded output and in an empty folder, so it loads no project's settings.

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

The README's picture of the gauges is drawn by `showcase.rs`, on a Mac, so that it has the macOS font:

```sh
cargo run -p sysbeat -- --snap docs/images/gauges.png --window gauges --scale 3
```

GitHub runs the same checks on macOS and Windows for pull requests and pushes to main, unless only
Markdown changed (`.github/workflows/ci.yml`), then starts the Windows build for a moment. They can
also be started by hand (`gh workflow run ci.yml`). The Rust version is pinned there, as a new one may
bring new lints.

## Release builds

- macOS: `scripts/bundle-macos.sh` makes `target/release/Sysbeat.app` for this Mac. Launch at login only
  works from this bundle, not from the bare binary. With `universal` it builds for Apple and Intel into
  `target/universal/` and leaves the app unsigned, for a release. The app needs macOS 13. That needs
  `rustup target add x86_64-apple-darwin x86_64-pc-windows-msvc`, the second only for the notices.
- Windows: `cargo build --release -p sysbeat --target x86_64-pc-windows-gnu`. `build.rs` adds the
  icon and the manifest, without which Windows refuses the taskbar strip. A release takes the program
  that the job "windows" in `.github/workflows/release.yml` builds on Windows.
- The icon is drawn in `crates/app/icon/`. After a change, make both icon files again by hand:
  - `sysbeat.icns`: `icon-16.svg` for 16 pt (16 and 32 px), `icon.svg` for the rest.
  - `sysbeat.ico`: `icon-16.svg` up to 24 px, `icon.svg` from 32 px. Set the `viewBox` of both to
    `42 42 428 428` first, as Windows icons have less margin.

### A release

Run the workflow "Release" on main (`gh workflow run release.yml`) and approve the environment
`release`. Nothing else is done by hand, and no file is changed for a release.

It picks the next version after the last tag: minor when there is a `feat:` commit since then, otherwise
patch, or what you pick as `level`; the first release is 0.1.0. The tag of the release is the only place
that holds the version. The build gets it in `APP_VERSION`; a normal build takes the one in `Cargo.toml`,
which stays. The notes are written from the commits.

After the tests and the build it waits for the approval. Then it signs, publishes `Sysbeat.dmg`,
`Sysbeat.exe`, `update.txt`, `update.txt.sig` and `THIRD-PARTY-NOTICES.txt` (the licences of what the
app contains, written by `release/notices.py` during the build), and points the cask in `phinbits/homebrew-tap` at the
new version. A private repository can't release: the run fails at its start.

- If the job "tap" fails, run only that job again.
- If "release" fails, run the failed jobs again, within 30 days. A draft it left behind is replaced, and
  a release already public from this commit is kept, so the tap still follows. A version lower than the
  latest release is refused.
- If a workflow on main changed since the run started, GitHub refuses to publish: start a new run.
- The file names must not change: README.md and the app link to them.
- The scripts in `release/` and `.github/next-version.sh` are the same as in PhinKey; only `app.conf`
  differs. Change both.

To try the signing on a Mac, set `MAC_CERTIFICATE_P12` and `MAC_CERTIFICATE_PASSWORD` to a throwaway
certificate, put its public half at `release/certificate.pem` in a copy of the repository, and run
`release/package.sh <version> <folder with the app and Sysbeat.exe> <new folder>`. It adds a keychain of
its own to the search list while it runs.

### Set up once

- A public repository. On a free plan a private one can't hold "release" back for approval.
- `release/certificate.pem`: the public half of the signing certificate. Without it nothing can be
  released. Changing the certificate cuts installed apps off from updates, and macOS asks them for their
  permissions again.
- Environment `release`: a required reviewer, deployments from `main` only, and the secrets
  `MAC_CERTIFICATE_P12` (base64) and `MAC_CERTIFICATE_PASSWORD`.
- Environment `tap`: deployments from `main` only, and the secret `TAP_DEPLOY_KEY`, a deploy key that
  can write only to the tap.
- Make both environments before the first run: GitHub creates a missing one without any protection.

## Rules

- Never change `APP_ID`, or the keys of modules, toggles, `Part`, `Place`, `When`, `BarWidth`,
  `Backing`, `Corners`, `LabelAt`, `Limits` and `Swatch`, or the ids of the bundled plugins' bars: saved settings and
  the login entry depend on them. The keys of `Part`, `BarWidth`,
  `Backing`, `Corners`, `LabelAt`, `Limits` and `Swatch` are in `sysbeat.json` too.
- Gauges are drawn in one ink unless a module has a color. Without one the look must stay the same, and
  the menu bar image a template. With one, `menu_bar_dark` says what ink the plain parts need.
- Redraw only when a displayed value changed. The app must stay close to idle: with nothing shown it
  uses no CPU at all.
- One failing metric is logged and shown as a dash. It must not stop the others.
- On Windows, don't use sysinfo for GPU or traffic. It adds up unlike GPU engines, and doesn't say
  which adapters are hardware, so VPN and WSL traffic would count twice.
- On macOS, list processes with `ps`, not sysinfo, which can't see those of other users.
- The app itself contacts two outside servers: one tells the public IP, the other's answer time is
  the latency. Both only while the network panel is open, and each has a switch. GitHub is a third, when
  the user presses "Add", "Update" or "Check now", and for a newer Sysbeat as the popup is opened.
- The only requests that may run without a press are those of the usage modules and the look for a newer
  Sysbeat. The first only once the user turned one on, only while it is needed, and at least 5 minutes
  apart (`usage::shortest`). The second only as the user opens the popup, at most once a day, and it has a
  switch. Add no others, and no timer for these.
- There is always something to click: without it, Settings and Quit would be out of reach. So the tray
  icon hides only on Windows, and only while the strip is on the taskbar. Neither has a menu:
  a right-click opens the overview, and Quit is at the end of the settings.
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
