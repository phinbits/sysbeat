<p align="center"><img src="crates/app/icon/icon.svg" width="112" alt="Sysbeat icon"></p>

<h1 align="center">Sysbeat</h1>

<p align="center">A light system monitor for macOS and Windows that shows only what you ask for.</p>

<p align="center"><img src="docs/images/gauges.png" width="840" alt="Sysbeat's gauges for CPU, memory, network and battery in the Standard, Compact, Bars and Pies looks, with colors by level, with charts and with colors of their own, and in the macOS menu bar, on the Windows taskbar and floating"></p>

## Why Sysbeat

- **Light:** it reads only what you turned on and have a use for, and rests while the screen is locked.
- **Yours to arrange:** label, number, bar, pie or chart, in any order, with color if you like, in the menu bar, on the taskbar or floating. [All settings](docs/settings.md)
- **Profiles:** other settings on battery, with an external display, or whenever you like.
- **Alerts:** a notification when a level passes a limit you pick.
- **Plugins:** turn any script into a gauge, or add somebody else's by a GitHub link. [How they work](docs/plugins.md), [write one](skills/sysbeat-plugin/references/format.md)
- **AI usage:** how much of your Claude, Codex, Antigravity or OpenCode Go limits is used. [Set it up](docs/ai-usage.md)

## What it shows

CPU, GPU, memory, network, disk and battery. Click a gauge for its charts and details, or right-click for the overview.

<p align="center"><img src="docs/images/popup.png" width="840" alt="Three Sysbeat panels: the overview, CPU and GPU details, and the settings of a gauge's style"></p>

## Get it

On macOS 13 or later, with [Homebrew](https://brew.sh):

```sh
brew install --cask phinbits/tap/sysbeat
```

Or download [Sysbeat.dmg](https://github.com/phinbits/sysbeat/releases/latest/download/Sysbeat.dmg)
(Apple silicon and Intel) and drag Sysbeat into Applications.

Apple hasn't notarized Sysbeat, so macOS stops its first start. Then open **System Settings → Privacy &
Security** and press **Open Anyway**.

On Windows, download [Sysbeat.exe](https://github.com/phinbits/sysbeat/releases/latest/download/Sysbeat.exe)
and run it. If Windows says it protected your PC, press **More info**, then **Run anyway**.

### Build it yourself

You need [Rust](https://rustup.rs) 1.101 or later. On macOS, this makes `target/release/Sysbeat.app`:

```sh
sh scripts/bundle-macos.sh
```

On Windows, this makes `target\release\sysbeat.exe`:

```sh
cargo build --release -p sysbeat
```

## Good to know

- Sysbeat sends nothing about you anywhere. With the network panel open it asks `checkip.amazonaws.com` for your public IP and measures the latency to `1.1.1.1`. Each has a switch.
- The AI usage modules are off until you turn them on. [What they ask, and whom](docs/ai-usage.md)
- A release looks for a newer version at most once a day, when you open it. You can turn that off, and nothing installs unless you press "Update".
- A plugin runs with all your rights, so only turn on those you trust.
- [Every request Sysbeat makes](docs/network.md)

## Contributing

[Development](docs/development.md) explains the code, the rules it follows and the checks to run. Please report security problems privately, as [SECURITY.md](SECURITY.md) says.

## License

[MIT](LICENSE). Made by Nguyen Tran (Dan), [@dandehoon](https://github.com/dandehoon).
