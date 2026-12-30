# Sysbeat

A small system monitor for macOS and Windows. It shows live gauges in the menu bar, on the taskbar or in
a floating widget. A click opens charts and details.

It is made to be cheap to leave running: it only reads what you turned on and can see, and it rests
while the screen is locked or the displays are off.

## What it shows

| Module | Gauge | Its panel adds |
| --- | --- | --- |
| CPU | Load | Each core, load average (macOS), uptime, top processes |
| GPU | Load | Nothing more yet |
| Memory | Use | What it is used for, top processes |
| Network | Download and upload | Totals, connection, latency, local and public IP |
| Disk | Use of the system's disk | All drives, reads and writes |
| Battery | Level | Time left, power, health and charge cycles (macOS) |

- **Gauges:** label, number, bar, pie or chart, in any order, set once for all of them.
- **A module's own style:** change what you like for one gauge, the rest follows the default.
- **Colors:** leave a gauge as it is, give it one color, or let the color follow its level.
- **Alerts:** get a notification when a level passes a limit you pick.
- **Profiles:** use other settings on battery, with an external display, or whenever you like.
- **AI usage:** how much of your Claude, Codex, Antigravity or OpenCode Go limits is used.
- **Plugins:** add your own modules with any script.

## AI usage

These modules come with the app and are off until you turn them on. One is listed only when its tool
is found. The panel shows every limit, in percent used, and when it resets. Each limit is a gauge of
its own, see [Limits](#limits), so you can show only your session, only your week, or both and differently.

| Module | Limits | Shown at first |
| --- | --- | --- |
| Claude | Session, Week, Fable | Session, Week |
| Antigravity | Gemini 5h, Gemini week, Claude 5h, Claude week | Gemini 5h, Gemini week |
| Codex | Session, Week | Both |
| OpenCode Go | Rolling, Week, Month | Rolling, Week |

| Module | Needs | Asks at most every | Another account |
| --- | --- | --- | --- |
| Claude | [Claude Code](https://claude.com/claude-code), signed in with a subscription | 15 minutes | Its config folder (`CLAUDE_CONFIG_DIR`) |
| Antigravity | `agy`, signed in | 5 minutes | Not possible |
| Codex | [Codex CLI](https://github.com/openai/codex), signed in | 5 minutes | Its home folder (`CODEX_HOME`) |
| OpenCode Go | An OpenCode Go key | 5 minutes | Where its key is |

The programs are looked for in `PATH` and in the usual places: Homebrew, `~/.local/bin`, Bun and npm.
None of them is sent a prompt, so this uses nothing of your limits. Sysbeat never reads or keeps the
login of Claude Code, Codex or agy. A failure is shown in place of the value, and tried again after the
same time.

"Check every" on the module's page asks less often: at the time above, twice or four times that.

The OpenCode Go key is taken from `OPENCODE_API_KEY`, or else from OpenCode's
`~/.local/share/opencode/auth.json`. Newer versions of OpenCode keep keys in a database instead,
which Sysbeat doesn't read: put the key in a file of its own and name that file, as below.

### Multiple accounts

"Customize" on the module's own settings page (Settings, then Plugins, then its name) copies its `plugin.json` into your plugins folder and opens
it. Your copy replaces the built-in one. Add an entry to `instances` for each account, with what tells
it apart in `args`:

```json
{
  "name": "Claude",
  "command": ["sysbeat", "usage", "claude"],
  "interval": 900,
  "percent": true,
  "instances": [
    { "id": "home", "name": "Claude", "label": "CL" },
    { "id": "work", "name": "Claude work", "label": "CLW", "args": ["~/.claude-work"] }
  ]
}
```

Leave `args` out for your usual account. For another one, give the folder that you sign in with, as in
`CLAUDE_CONFIG_DIR=~/.claude-work claude`. For OpenCode Go, give `env:NAME` for an environment
variable, or the path of a file that holds the key or is an `auth.json`. Never put the key itself in
`args`. Each account is a module of its own, off until you turn it on.

## Using it

- Click a gauge to open its panel, and right-click for the overview.
- The gear at the top right leads to the settings. Quit is at the end of them.
- When the menu bar or taskbar has no room, the gauges float. You can change that under "Show gauges".

## Default style

"Default style" at the top of the settings says how every gauge looks:

- **Look:** four ready-made ones, after which you can change any row below.

  | Look | Label | Parts | Box |
  | --- | --- | --- | --- |
  | Standard | Above | Label, value, bar | Each |
  | Compact | Beside | Label, bar | Each |
  | Bars | None | Bar | Shared |
  | Pies | Beside | Label, pie | Each |

- **Parts:** switch Label, Value, Bar, Pie and Chart on or off, and drag them into the order you like.
  With the label above, it and the value stay together and move as one.
- **Label:** above the value, or beside it as upright letters. A label of more than 3 characters stays
  above.
- **Color, Width and Corners**, see [Colors](#colors).
- **Box** behind the bars, and whether one plugin's **Limits** stand close together (Joined) or apart.
  These two are about neighbouring gauges, so they are the same for all.

## A module's own style

A module's page says what it does: on or off, its label (up to 6 characters), and its alert. "Style"
there leads to how its gauge looks: parts, label position, color, width and corners. It follows the
default in everything you haven't changed. A dot marks what you changed, and "Reset to default" takes
it all back. A look never touches these changes. A module that can't show any of the default's parts,
such as the network with a bar, keeps its usual ones.

## Limits

A module that reports several limits lists them on its page. Each has a switch, can be dragged to
another place, and has a page of its own with "Show gauge", "Label", "Style" and "Alert at". An alert
works with the gauge hidden. A click on any of the gauges opens the module's panel. The overview shows
the first shown limit that is known.

## Colors

"Color" is no color, one of eight, or "By level": orange from 80% and red from 90%, and for the
battery orange at 20% and red at 10%. Network rates have no levels, so only one color. The color goes
to the gauge's value, bar and chart, and to the module's graph in the popup (not to the network's). A
module's own choice comes first, then the color a plugin suggests, then the default one.

Other levels and colors can't be picked in the app. A plugin can suggest them with `colors`, and you can
set them in the settings file, while Sysbeat isn't running:

- macOS: `~/Library/Application Support/dev.sysbeat.app/prefs.json`
- Windows: `%APPDATA%\dev.sysbeat.app\prefs.json`

```json
{
  "default_color": [[0, "green"], [70, "#ffaa00"], [95, "red"]],
  "plugin.weather_color": "teal",
  "plugin.claude:week_color": "none"
}
```

`default_color` is the default style's, `<module>_color` a module's own, and `<module>:<limit>_color` one
limit's.

A color is `red`, `orange`, `yellow`, `green`, `teal`, `blue`, `purple`, `pink` or `#rrggbb`, and
`"none"` is no color. The named ones are adjusted to light and dark bars, `#rrggbb` stays as written.
A list holds up to 8 `[percent, color]` steps, each from that percentage up. In `battery_color` each is
from that percentage down. A list in `default_color` is turned round for the battery: from 80% up
becomes from 20% down. An unusable value is ignored.

## Network requests

Sysbeat sends nothing about you anywhere. Two requests go out, only while the network panel is open, and
each has a switch in the network settings:

- `checkip.amazonaws.com` tells your public IP.
- A connection to `1.1.1.1` measures the latency.

The AI usage modules ask for your usage only if you turn them on, and only while one is shown, has an
alert, is set to "Read: Always" or is [used by a plugin](#using-other-modules) that is needed. So with a
gauge in sight they ask in the background.

- Claude, Codex and Antigravity are asked through their own programs, which contact Anthropic, OpenAI
  and Google. Those programs may make other requests of their own.
- For OpenCode Go, the system's `curl` sends your key to `opencode.ai`.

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

A plugin is a folder with a `plugin.json`. "Plugins" in the settings lists all of them, the AI usage
ones too, and the settings page itself lists only those that are on. "Open folder" on that page leads
to where a plugin goes:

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
| `interval` | Seconds between runs, 10 by default. "Check every" on its page can make that twice or four times as long, up to a day. |
| `percent` | `true` if it reports a percentage, which adds a bar, a chart and alerts. |
| `chars` | Room for the value in the gauge, 3 to 10 characters, 4 by default. |
| `colors` | The color it suggests, as under [Colors](#colors). Your own choice wins. A list needs `percent`. |
| `bars` | Up to 6 limits it can report, each a gauge of its own, see [Several limits](#several-limits). Needs `percent`. |
| `options` | Up to 6 options of its own, see [Options](#options). |
| `instances` | Up to 8 modules from this one plugin, see below. |
| `uses` | Up to 8 module keys whose readings the command gets, see [Using other modules](#using-other-modules). |

A program with a slash is looked up from the plugin's folder. Any other is looked up in `PATH` and the
usual places, such as Homebrew. The program `sysbeat` is the app itself.

Each entry of `instances` has an `id` (letters, digits, - and _) and a `name`, and may have a `label`
and `args`, which are added to the command. Each is a module of its own, with its own gauge, alert,
place and switch. Words of a command are passed as written, with no shell: `~` or `$HOME` stay as they
are, though `sysbeat usage` itself reads a leading `~/` as your home folder.

The command prints one line of JSON per reading. All keys are optional:

```json
{"value": "21°", "percent": 42, "detail": "Hanoi", "lines": [["Wind", "3 m/s"], ["A caption"]]}
```

A line with a third item is drawn with a bar: `["Weekly", "46%, resets Friday", 46]`. It can be `null`
while unknown.

A plugin with `bars` also reports them by id: `"bars": {"session": 23, "week": 48}`.

It can print one line and end, and is then run again after the interval. Or it can stay and print a line
whenever there is news, at least every three intervals, which saves starting it each time.

What a command that ended said is kept while the app runs. It isn't run again before the chosen
interval has passed, also when you close and reopen the popup. After a failure that is 15 minutes at most.
No new run starts while nothing needs the module, and one that is due then starts as soon as something
does. For `sysbeat usage` commands the interval holds across folders, so for a changed copy too.

**A plugin runs with all your rights**, so only turn on those you trust. It stays off until you do, and its page
shows the command first. The built-in ones show none, as they run Sysbeat itself. If the command in
`plugin.json` changes later, the plugin is off again. Sysbeat can't notice changes inside the script that
the command runs.

When a command ends, everything it started is stopped too. A command that still runs 30 seconds after
nothing needs its module is stopped in the same way.

Names, labels and texts are shown without control and invisible characters.

### Several limits

A plugin that measures more than one thing of the same kind can declare a bar for each:

```json
{
  "name": "Claude",
  "command": ["./usage.sh"],
  "percent": true,
  "bars": [
    { "id": "session", "name": "Session" },
    { "id": "week", "name": "Week", "label": "WK", "text": false },
    { "id": "fable", "name": "Fable", "on": false }
  ]
}
```

Each has an `id` (letters, digits, - and _, not starting with -), by which your choices are saved, and a `name` of up to 12
characters. It may have:

- `"label"`: up to 4 characters for its gauge. Left out, the first has the plugin's label and the others
  one made from their name.
- `"on": false`: its gauge is hidden until you turn it on.
- `"text": false`: a suggestion that its gauge has no label and value where the default style has them.
  It isn't your change, so "Style" still says Default.

The command reports them in percent:

```json
{"percent": 48, "bars": {"session": 23, "week": 48}, "lines": [["Session", "23%", 23], ["Week", "48%", 48]]}
```

One that is missing or `null` is unknown. Ids that weren't declared are ignored. While at least one
declared bar is known, each gauge shows its own: the number, color, chart and alert of that limit. Without
any, the first shown gauge shows `percent` and `value` as usual, and the others are unknown. The panel
always shows all `lines`.

### Options

A plugin can have up to 6 options, which you set on its page. One is an on/off switch, or with
`choices` a list of up to 5 to pick one from:

```json
{
  "name": "Weather",
  "command": ["./weather.sh"],
  "options": [
    { "id": "rain", "name": "Show rain", "default": true },
    {
      "id": "unit",
      "name": "Unit",
      "default": "c",
      "choices": [{ "id": "c", "name": "°C" }, { "id": "f", "name": "°F" }]
    }
  ]
}
```

The command gets each as an environment variable, `SYSBEAT_OPTION_` and the id in capitals: `1` or `0`
for a switch, the id of the choice for a list. Here that is `SYSBEAT_OPTION_RAIN=1` and
`SYSBEAT_OPTION_UNIT=c`. They are never part of the command line, so changing one doesn't turn the
plugin off.

- An `id` has letters, digits and _, and `default` is `true` or `false`, or the id of a choice.
- A name of an option has up to 24 characters, of a choice up to 10, and those of one list up to 24 in
  all. Choice ids may also have a -.
- A change runs the command again at once, and restarts one that stays. `sysbeat usage` commands keep
  their least time between two runs.

Both `bars` and `options` are the same for all `instances`, and each instance has its own choices.

### Using other modules

With `uses`, a command gets what other modules say. A key is `cpu`, `gpu`, `memory`, `network`,
`disk`, `battery`, or `plugin.<folder>`, as in `plugin.claude`, with `.<id>` added for an instance.

Sysbeat writes one line of JSON on the command's standard input, with every key of `uses`:

```json
{"plugin.claude":{"value":"42%","percent":42},"plugin.codex":null,"battery":{"value":"80%","percent":80}}
```

- `value` is the module's text. `percent` is a whole number, only for a percentage, and `detail` is
  there when the module has one.
- A module with `bars` also has `"bars": {"session": 23, "week": 48}`, every known one, shown or not.
  `value`, `percent` and `detail` are what the plugin itself said, which for the usage modules is the
  fullest limit.
- A module that is off, unknown, not read yet or without a value or bar is `null`.

A command gets a line when it starts, and a new one whenever a value changes while it runs. Only the
newest counts: what it didn't read in time is skipped. Its input stays open as long as it runs, so read
one line (`read -r line`) and don't read to the end. A command that stays may answer each line it gets,
and need not print until then.

A module that is on is read while a plugin that uses it is needed, also when its own gauge is hidden.
While you are away, that is only when the plugin that uses it is set to "Read: Always". `uses` never
turns a module on. The command starts once every used module that is on was read, or after 30 seconds.

A plugin can't use itself, nor a plugin that has `uses`.

This "AI" plugin shows the fullest of the usage modules. It needs `sh` and [jq](https://jqlang.org),
and `chmod +x worst.sh`:

```json
{
  "name": "AI",
  "command": ["./worst.sh"],
  "interval": 60,
  "percent": true,
  "uses": ["plugin.claude", "plugin.codex", "plugin.agy", "plugin.opencode-go"]
}
```

```sh
#!/bin/sh
read -r line
printf '%s\n' "$line" | jq -c '
  [to_entries[] | select(.value.percent != null)
    | {name: (.key | ltrimstr("plugin.")), percent: .value.percent}]
  | sort_by(-.percent)
  | {percent: .[0].percent, detail: .[0].name, lines: map([.name, "\(.percent)%", .percent])}'
```

### Using another tool

A plugin can turn what another program says into this format. As an example only, this one is for
[CodexBar](https://github.com/steipete/CodexBar)'s command line and needs
[jq](https://jqlang.org). Check what your version of `codexbar` prints, as its fields may differ.

```json
{ "name": "CodexBar", "label": "CBAR", "command": ["./usage.sh"], "interval": 300, "percent": true }
```

```sh
#!/bin/sh
codexbar usage --provider codex --format json |
  jq -c '.[0].usage.primary | {percent: .usedPercent, detail: .resetDescription}'
```

## Contributing

[AGENTS.md](AGENTS.md) explains the code, the rules it follows and the checks to run.
