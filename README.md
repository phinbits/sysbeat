# Sysbeat

A small system monitor for macOS and Windows. It shows live gauges in the menu bar, on the taskbar or in
a floating widget. A click opens charts and details.

It is made to be cheap to leave running: it only reads what you turned on and can see, and it rests
while the screen is locked or the displays are off.

> The Windows version passes its tests and starts, but nobody has tried it on a real desktop yet.

## What it shows

| Module | Gauge | Its panel adds |
| --- | --- | --- |
| CPU | Load | Each core, load average (macOS), uptime, top processes |
| GPU | Load | Nothing more yet |
| Memory | Use | What it is used for, top processes |
| Network | Download and upload | Totals, connection, latency, local and public IP |
| Disk | Use of the system's disk | All drives, reads and writes |
| Battery | Level | Time left, power, health and charge cycles (macOS) |

- **Gauges:** choose a label, number, bar or chart for each module, and drag them into any order.
- **Alerts:** get a notification when a level passes a limit you pick.
- **Profiles:** use other settings on battery, with an external display, or whenever you like.
- **Plugins:** add your own modules with any script.

## Using it

- Click a gauge to open its panel, and right-click for the overview.
- The gear at the top right leads to the settings. Quit is at the end of them.
- When the menu bar or taskbar has no room, the gauges float. You can change that under "Show gauges".

## Network requests

Sysbeat sends nothing about you anywhere. Two requests go out, only while the network panel is open, and
each has a switch in the network settings:

- `checkip.amazonaws.com` tells your public IP.
- A connection to `1.1.1.1` measures the latency.

## Building

You need [Rust](https://rustup.rs) 1.101 or later. There are no ready-made downloads yet.

On macOS, this makes `target/release/Sysbeat.app`:

```sh
sh scripts/bundle-macos.sh
```

On Windows, this makes `target\release\sysbeat.exe`:

```sh
cargo build --release -p sysbeat
```

The macOS app isn't signed with a developer certificate, so other Macs will refuse to open it at first.

## Plugins

A plugin is a folder with a `plugin.json`. "Open folder" in the settings leads to where it goes:

- macOS: `~/Library/Application Support/Sysbeat/plugins`
- Windows: `%APPDATA%\Sysbeat\plugins`

```json
{ "name": "Weather", "label": "WX", "command": ["./weather.sh"], "interval": 60 }
```

| Key | Meaning |
| --- | --- |
| `name` | Required. Up to 24 characters. |
| `command` | Required. The program and its arguments, up to 300 characters in all. |
| `label` | Up to 4 characters for the gauge. Made from the name if left out. |
| `interval` | Seconds between runs, 10 by default. |
| `percent` | `true` if it reports a percentage, which adds a bar, a chart and alerts. |
| `chars` | Room for the value in the gauge, 3 to 10 characters, 4 by default. |

A program with a slash is looked up from the plugin's folder. Any other must be in the system's own `PATH`,
which has no Homebrew folders when the app is started from Finder. Use a full path for those, such as
`/opt/homebrew/bin/node`.

The command prints one line of JSON per reading. All keys are optional:

```json
{"value": "21°", "percent": 42, "detail": "Hanoi", "lines": [["Wind", "3 m/s"], ["A caption"]]}
```

It can print one line and end, and is then run again after the interval. Or it can stay and print a line
whenever there is news, at least every three intervals, which saves starting it each time.

**A plugin runs with all your rights**, so only turn on those you trust. It stays off until you do, and its page
shows the command first. If the command in `plugin.json` changes later, the plugin is off again. Sysbeat
can't notice changes inside the script that the command runs.

When a command ends or its module isn't needed, everything it started is stopped too.

## Contributing

[AGENTS.md](AGENTS.md) explains the code, the rules it follows and the checks to run.
