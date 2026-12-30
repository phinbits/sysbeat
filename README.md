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
- **Alerts:** get a notification when a level passes one or more limits you pick.
- **Profiles:** use other settings on battery, with an external display, or whenever you like.
- **AI usage:** how much of your Claude, Codex, Antigravity or OpenCode Go limits is used.
- **Plugins:** add your own modules with any script, or somebody else's by a GitHub link.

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
| Claude | [Claude Code](https://claude.com/claude-code), signed in with a subscription | 5 minutes | Its config folder (`CLAUDE_CONFIG_DIR`) |
| Antigravity | `agy`, signed in | 5 minutes | Not possible |
| Codex | [Codex CLI](https://github.com/openai/codex), signed in | 5 minutes | Its home folder (`CODEX_HOME`) |
| OpenCode Go | An OpenCode Go key | 5 minutes | Where its key is |

The programs are looked for in `PATH` and in the usual places: Homebrew, `~/.local/bin`, Bun and npm.
None of them is sent a prompt, so this uses nothing of your limits. Sysbeat never reads or keeps the
login of Claude Code, Codex or agy. A failure is shown in place of the value, and tried again after the
chosen time, or after 15 minutes if that is shorter. Claude is always tried again after 15 minutes, as
its service refuses frequent requests.

"Check every" on the module's page says how often to ask. Claude is asked every 15 minutes, and you can
choose 5, 30 or 60. The others are asked every 5 minutes, or 2, 4 or 8 times as seldom. "Other" takes
any number of minutes from 5 up to a day.

The OpenCode Go key is taken from `OPENCODE_API_KEY`, or else from OpenCode's
`~/.local/share/opencode/auth.json`. Newer versions of OpenCode keep keys in a database instead,
which Sysbeat doesn't read: put the key in a file of its own and name that file, as below.

### Multiple accounts

"Customize" on the module's own settings page (Settings, then Plugins, then its name) makes a
`sysbeat.json` of your own in your plugins folder, and opens that folder. All it says is which built-in
plugin it is [based on](skills/sysbeat-plugin/references/format.md#based-on-a-bundled-plugin), so it
keeps getting that one's changes. It takes its place. Add an entry to `instances` for each account,
with what tells it apart in `args`:

```json
{
  "based_on": "claude",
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
- "Update every" in the settings is how often the gauges change: every 1, 2, 3, 5 or 10 seconds.
- Where a number can be typed, Enter or a click elsewhere takes it, and Escape leaves it as it was. A
  number out of range becomes the nearest one there can be.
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

  Styles that your [plugins](#plugins) share stand after them. Picking one copies its values into your
  settings, so it stays when the plugin goes.

- **Parts:** switch Label, Value, Bar, Pie and Chart on or off, and drag them into the order you like.
  With the label above, it and the value stay together and move as one.
- **Label:** above the value, or beside it as upright letters. A label of more than 3 characters stays
  above.
- **Color, Width and Corners**, see [Colors](#colors).
- **Box** behind the bars, and whether one plugin's **Limits** stand close together (Joined) or apart.
  These two are about neighbouring gauges, so they are the same for all.

## A module's own style

A module's page says what it does: on or off, its label (up to 6 characters), and its
[alerts](#alerts). "Style" there leads to how its gauge looks: parts, label position, color, width and
corners. It follows the default in everything you haven't changed. A dot marks what you changed, and
"Reset to default" takes it all back. A look never touches these changes. A module that can't show any of the default's parts,
such as the network with a bar, keeps its usual ones.

## Limits

A module that reports several limits lists them on its page. Each has a switch, can be dragged to
another place, and has a page of its own with "Show gauge", "Label", "Style" and "Alert at". An alert
works with the gauge hidden. A click on any of the gauges opens the module's panel. The overview shows
the first shown limit that is known.

## Alerts

"Alert at" sends a notification when a level is passed for 10 seconds. Any number of the levels can be
on, and none means no alerts. They are 80, 90 and 95%, and for the battery 10, 20 and 30% left. "+" adds
a level of your own, from 1 to 99%, up to two of them. One of your own is gone once you switch it off.

Each level tells once, and again only after the value has gone 5 points back. Passing several at once
gives one message.

## Colors

"Color" is no color, one of eight, or "By level": orange from 80% and red from 90%, and for the
battery orange at 20% and red at 10%. Network rates have no levels, so only one color. The color goes
to the gauge's value, bar and chart, and to the module's graph in the popup (not to the network's). A
module's own choice comes first, then the color a plugin suggests, then the default one.

With two steps you can type the percentage of each, below "Color". One step can't reach or pass the
other. Other colors, and more or fewer steps, can't be picked in the app. A plugin can suggest them with
`colors`, and you can set them in the settings file, while Sysbeat isn't running:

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
alert, is set to "Read: Always" or is [used by a plugin](skills/sysbeat-plugin/references/format.md#using-other-modules) that is needed. So with a
gauge in sight they ask in the background.

- Claude, Codex and Antigravity are asked through their own programs, which contact Anthropic, OpenAI
  and Google. Those programs may make other requests of their own.
- For OpenCode Go, the system's `curl` sends your key to `opencode.ai`.

GitHub is asked only when you press "Add" or "Update" for a [plugin](#from-github), through the system's
`curl` and without any login. Sysbeat never looks for updates by itself. Plugins that you turned on make
whatever requests they like.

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

A plugin adds modules, styles for the [default style](#default-style), or both. It is a folder with a
`sysbeat.json` that names a command, which prints what to show. "Plugins" in the settings lists all of
them, the AI usage ones too, and the settings page itself lists only the modules that are on.

**A plugin runs with all your rights**, so only turn on those you trust. Every module that doesn't come
with Sysbeat is off at first. When you turn it on, a page shows where it is from and the whole command
it runs, and only "Turn on" there starts it. If the command changes, it is off and asks again. Styles
run nothing.

### From GitHub

"Add" on the Plugins page takes a link to a public repo, such as `github.com/owner/repo`, or to a folder
in one. It only downloads the plugin. One link brings all its modules, which are off.

The plugin's page shows its version, and "View code" opens exactly that version on GitHub. "Update" gets
the newest release, or the latest commit if there are none. "Remove" deletes the plugin with its folder.

- **What is checked:** Sysbeat remembers the version and a hash (SHA-256) of every downloaded file. After an
  update, or when a file was changed or is missing, all the plugin's modules are off and ask again.
  It looks at the files when it starts, when the settings, the Plugins page or the plugin's own page
  opens, and before you turn a module on.
- **What isn't:** nobody has reviewed the code. A script can also load more code from the internet each
  time it runs, and no hash shows that.

[Sharing a plugin](skills/sysbeat-plugin/references/format.md#sharing-a-plugin) says what a repo needs.

### Your own

"Open folder" on the Plugins page leads to where a plugin goes:

- macOS: `~/Library/Application Support/Sysbeat/plugins`
- Windows: `%APPDATA%\Sysbeat\plugins`

The smallest one is a `sysbeat.json` like this, with a `weather.sh` beside it that is executable:

```json
{ "name": "Weather", "label": "WX", "command": ["./weather.sh"], "interval": 60 }
```

```sh
#!/bin/sh
echo '{"value": "21°"}'
```

Sysbeat doesn't notice changes inside a script that you put there yourself. A plugin from before has a
`plugin.json`, which has to be renamed to `sysbeat.json`.

[The plugin format](skills/sysbeat-plugin/references/format.md) has all keys, what a command prints,
and `sysbeat check`, which tries a plugin without the app.

### Writing one with an AI agent

The [sysbeat-plugin skill](skills/sysbeat-plugin/SKILL.md) teaches Claude Code, Codex, OpenCode and
other agents to write and change plugins. Install it with the
[`skills`](https://github.com/vercel-labs/skills) command, adding `-g` for all your projects:

```sh
npx skills add dandehoon/sysbeat
```

## Contributing

[AGENTS.md](AGENTS.md) explains the code, the rules it follows and the checks to run.
