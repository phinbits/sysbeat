# The plugin format

A plugin is a folder with a `sysbeat.json`. It adds modules, shares styles, or both. Sysbeat looks for
plugins here, and "Open folder" under Settings, then Plugins, leads there:

- macOS: `~/Library/Application Support/Sysbeat/plugins`
- Windows: `%APPDATA%\Sysbeat\plugins`

The folder is named with up to 32 letters, digits, - and _. `sysbeat.json` is at most 64 KiB. The file was
called `plugin.json` before: rename an old one, as Sysbeat no longer reads it.

The file has one of two shapes:

- **One module:** the keys below stand at the top.
- **Lists:** a name for the whole plugin, and `modules`, `styles` or both. See
  [Several modules and styles](#several-modules-and-styles).

## Keys

```json
{ "name": "Weather", "label": "WX", "command": ["./weather.sh"], "interval": 60 }
```

| Key | Meaning |
| --- | --- |
| `name` | Required, unless `based_on` gives it. Up to 24 characters. |
| `command` | Required, unless `based_on` gives it. The program and its arguments, up to 300 characters in all. |
| `label` | Up to 4 characters for the gauge. Made from the name if left out. |
| `icon` | An SVG file in the plugin's folder, see [Icon](#icon). |
| `interval` | Seconds between runs, 10 by default. "Check every" on its page makes that longer: 2, 4 or 8 times, or any number of minutes up to a day. Only `sysbeat usage` commands can also run more often, down to every 5 minutes. |
| `percent` | `true` if it reports a percentage, which adds a bar, a chart and alerts. |
| `chars` | Room for the value in the gauge, 3 to 10 characters, 4 by default. |
| `colors` | The color it suggests, see [Colors](#colors). Your own choice wins. A list needs `percent`. |
| `bars` | Up to 6 limits it can report, each a gauge of its own, see [Several limits](#several-limits). Needs `percent`. |
| `options` | Up to 6 options of its own, see [Options](#options). |
| `instances` | Up to 8 modules from this one plugin, see below. |
| `uses` | Up to 8 module keys whose readings the command gets, see [Using other modules](#using-other-modules). |
| `based_on` | The name of a bundled plugin to take all other keys from, see [Based on a bundled plugin](#based-on-a-bundled-plugin). |

A program with a slash is looked up from the plugin's folder. Any other is looked up in `PATH` and the
usual places, such as Homebrew. The program `sysbeat` is the app itself.

Each entry of `instances` has an `id` (letters, digits, - and _) and a `name`, and may have a `label`,
made from its name if left out, and `args`, which are added to the command. Each is a module of its own,
with its own page, gauge, alert, place and switch. Words of a command are passed as written, with no shell: `~` or `$HOME` stay as they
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
interval has passed, also when you close and reopen the popup. After a failure that is 15 minutes at most,
and for `sysbeat usage claude` always 15.
No new run starts while nothing needs the module, and one that is due then starts as soon as something
does. For `sysbeat usage` commands the interval holds across folders, so for a plugin of your own
that runs one too.

**A plugin runs with all your rights**, so only turn on those you trust. Each module stays off until you
turn it on. The first time, a page shows where the plugin is from and the whole command, and only "Turn
on" there does it. The built-in ones ask nothing, as they run Sysbeat itself.

- If the command changes later, the module is off and asks again.
- For a plugin that you put into the folder yourself, Sysbeat doesn't notice changes inside the script
  that the command runs.
- For one added by its GitHub link, it does: see [Sharing a plugin](#sharing-a-plugin).

When a command ends, everything it started is stopped too. A command that still runs 30 seconds after
nothing needs its module is stopped in the same way.

Names, labels and texts are shown without control and invisible characters.

### Several modules and styles

A plugin with lists can have up to 8 modules and up to 8 styles, and needs at least one of either:

```json
{
  "name": "OpenRouter",
  "modules": [
    { "id": "credit", "name": "Credit", "command": ["./usage.sh", "credit"] },
    { "id": "keys", "name": "Keys", "command": ["./usage.sh", "keys"], "interval": 300 }
  ],
  "styles": [
    { "id": "neon", "name": "Neon", "parts": ["value", "bar"], "bar_width": "wide", "colors": "teal" }
  ]
}
```

- The top `name` is required, up to 24 characters. The keys of a module don't go there, but for
  [`icon`](#icon).
- A module has an `id` (up to 32 letters, digits, - and _) and any of the [keys](#keys) above, `based_on`
  too, but not `instances`. It is turned on by itself and has its own page.
- **Keep every `id` the same between versions.** The user's settings are saved by it. Changing from one
  shape to the other loses the settings of the modules too.
- `profiles` is kept for later. Sysbeat ignores it, and `check` says that it isn't supported yet.

A style is a look for the default style. It runs nothing, so nothing has to be turned on: it stands
under "Default style" after the app's own looks. Picking it copies its values into the user's settings,
where they stay when the plugin changes or goes. It sets only the keys it has, and needs at least one
besides its `id` and its `name` of up to 12 characters:

| Key | Values |
| --- | --- |
| `parts` | A list of those that show, from left to right: `label`, `value`, `bar`, `pie`, `chart`. At least one besides the label. |
| `label_position` | `above` or `beside` |
| `colors` | As under [Colors](#colors) |
| `bar_width` | `thin`, `medium` or `wide` |
| `bar_corners` | `square` or `rounded` |
| `bar_box` | `none`, `each` or `shared` |
| `limits` | `joined` or `apart` |

### Colors

A color is `red`, `orange`, `yellow`, `green`, `teal`, `blue`, `purple`, `pink` or `#rrggbb`, and
`"none"` is no color. The named ones are adjusted to light and dark bars, `#rrggbb` stays as written.
Instead of one color, a list of up to 8 `[percent, color]` steps colors by level, each from that
percentage up:

```json
{ "name": "Quota", "command": ["./quota.sh"], "percent": true, "colors": [[0, "green"], [70, "#ffaa00"], [95, "red"]] }
```

### Icon

`"icon": "icon.svg"` draws a module with an SVG image of the plugin instead of the plug. It is the
image's path from the plugin's folder, with `/` for folders in it. It is shown in the popup's lists and
overview, not in the menu bar, on the taskbar or in the widget, and not on the page that asks before a
plugin is turned on.

It can stand in a file that is one module, in an entry of `modules`, and at the top of a file with
lists, where it is the plugin's own. A module gets the first of these:

1. its own,
2. that of the bundled plugin it is `based_on`,
3. the plugin's,
4. the plug.

All `instances` share their module's icon.

```xml
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">
  <path d="M3 13.75h10M8 10.75v-8.5"/>
</svg>
```

It is drawn at 14 points in one colour, which follows the theme. The image needs a `viewBox`, or a
`width` and a `height`. So that it is drawn at once, it has at most 16 KiB, 32 shapes, and 512 commands
in one `path`.

- **Colours:** `currentColor`, `none`, `transparent` or no colour at all. A colour of its own, such as
  `#000`, `red`, `black` or `rgb()`, is refused. So is `inherit`.
- **Fill:** a shape with a `stroke` but no `fill` is only outlined, while a browser would fill it too. Give
  it `fill="currentColor"` for both.
- **Shapes only:** `path`, `circle`, `ellipse`, `rect`, `line`, `polyline`, `polygon` and `g`, with their
  plain attributes. No script, style sheet, text, image, gradient, mask or reference to anything.
  Remove what an editor adds of its own, such as `<defs>`, `<metadata>` and attributes with a `:`.
- **No animation, no dashes, and no part hidden with `visibility`.** `display="none"` hides one.
- The path follows the file name rules of [Sharing a plugin](#sharing-a-plugin). Neither the image
  nor a folder on the way to it may be a link. The plugin's folder itself may be one.

A bad icon is an error like any other wrong value: the module can't be used, and the note says why.
Draw your own rather than a company's logo, which is a trademark.

### Based on a bundled plugin

With `based_on`, a plugin takes every top-level key that it doesn't have from a bundled plugin, so it
also gets that one's later changes. The names are `claude`, `agy`, `codex` and `opencode-go`. A key
that it does have replaces the bundled one as a whole: to change one bar, write all of `bars`.

```json
{ "based_on": "claude", "command": ["./my-usage.sh"], "interval": 60 }
```

- In a folder of the same name, such as `claude`, it takes the bundled one's place. "Customize" on
  that module's page makes such a file, with `based_on` alone. In any other folder it is one more plugin.
- It is your own plugin: it is off until you allow its command. In
  the bundled one's place with the same command, a module that was on stays on.
- The bundled one's [icon](#icon) comes along, unless the file has one of its own.
- `label` and the bars' `id`s come from the bundled one too. A new `command` may report its `bars`,
  or set `bars` to its own.

The bundled `sysbeat.json` files are in
[Sysbeat's repository](https://github.com/dandehoon/sysbeat/tree/main/plugins). Their commands are
`sysbeat usage claude`, and the same with `agy`, `codex` or `opencode-go`.

### Another account

These commands take one more word, which says whose usage it is. Without it, that is your usual account.
So give each account an entry in `instances`, the usual one without `args`:

```json
{
  "based_on": "claude",
  "instances": [
    { "id": "home", "name": "Claude", "label": "CL" },
    { "id": "work", "name": "Claude work", "label": "CLW", "args": ["~/.claude-work"] }
  ]
}
```

| Plugin | The word for another account |
| --- | --- |
| `claude` | The config folder that it is signed in with, as in `CLAUDE_CONFIG_DIR=~/.claude-work claude` |
| `codex` | Its home folder, as in `CODEX_HOME` |
| `opencode-go` | `env:NAME` for an environment variable, or the path of a file that holds the key or is an `auth.json`. Never the key itself |
| `agy` | Not possible |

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
`disk`, `battery`, or `plugin.<folder>`, as in `plugin.claude`, with `.<id>` added for an instance or an
entry of `modules`. The folder of a plugin added by link is named after its owner and repo, as in
`plugin.alice-openrouter.credit`.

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

## Sharing a plugin

Put the plugin into a public GitHub repo, with `sysbeat.json` at the top or in a folder. Others press
"Add" under Settings, then Plugins, and give one of these links:

- `github.com/owner/repo` for a whole repo. One link brings all its modules and styles.
- `github.com/owner/repo/tree/main/folder` for one folder of a repo, which is then the whole plugin.
  Instead of `main` it can be any branch or tag without a slash in its name, or a commit that is part
  of the repo's default branch. GitHub shows the commits of forks under the repo's address too, so any
  other commit could be somebody else's.

Adding only downloads the files. It runs nothing, and all modules are off.

- **Versions:** without a branch or tag in the link, it gets the newest release, or the latest commit
  of the default branch if there is no release. A link with a branch follows that branch, and one with a
  tag stays there. "Update" on the plugin's page looks for a newer one, only when it is pressed. It
  still works when the repo is renamed, but refuses another repo that took over the name.
- **After an update** all its modules are off and ask again.
- **Changed files:** Sysbeat remembers each downloaded file and compares it when it starts, when the
  settings, the Plugins page or the plugin's own page opens, and before a module is turned on. If one
  was changed or is missing, all modules of the plugin are off and ask again. So a script must not write
  into a file of the repo. Other files that it makes, such as a cache, are left alone, also by an update.
- **What this doesn't show:** a script can load more code from the internet at each run.
- **Limits:** 200 files, 5 MB for one and 10 MB in all, only of the plugin's folder for a link to a
  folder. No links to other files (symlinks) and no submodules. File names must work on macOS and
  Windows. No `desktop.ini`, `autorun.inf`, `.url`, `.scf`, `.lnk`, `.theme`, `.website`, `.library-ms`
  or `.searchConnector-ms`, which can act on Windows as soon as their folder is opened.
- Scripts keep the permission to run that they have in git: `git update-index --chmod=+x usage.sh`
  sets it on Windows.

## Checking a plugin

`sysbeat check <folder>` reads the folder's `sysbeat.json` as the app does, runs each module's command
once with the options at their defaults, and says what the app would make of its first line. For a style
it says what it sets. It also warns about keys that the format doesn't have, and about a module with
`percent` whose output has none. It reads and changes no settings.

On macOS the program is `/Applications/Sysbeat.app/Contents/MacOS/sysbeat`:

```sh
/Applications/Sysbeat.app/Contents/MacOS/sysbeat check ~/Library/Application\ Support/Sysbeat/plugins/weather
```

On Windows it is `sysbeat.exe`, which prints only into a pipe:
`& "C:\path\to\sysbeat.exe" check <folder> | Write-Output` in PowerShell.

It exits with 0 when all is well, and with 1 when there is a problem. Warnings alone don't fail it. A
command has 30 seconds for its first line, and is then stopped with everything it started, as it
also is when the check is interrupted or ended. A command
that `uses` modules gets a made-up line. The command has the environment of the shell that runs the
check, which an app started from the Finder or at login doesn't.
