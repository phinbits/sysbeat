# Using Sysbeat

## What it shows

| Module | Gauge | Its panel adds |
| --- | --- | --- |
| CPU | Load | Each core, load average (macOS), uptime, top processes |
| GPU | Load | Nothing more yet |
| Memory | Use | What it is used for, top processes |
| Network | Download and upload | Totals, connection, latency, local and public IP |
| Disk | Use of the system's disk | All drives, reads and writes |
| Battery | Level | Time left, power, health and charge cycles (macOS) |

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

  Styles that your [plugins](plugins.md) share stand after them. Picking one copies its values into your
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

- macOS: `~/Library/Application Support/com.phinbits.sysbeat/prefs.json`
- Windows: `%APPDATA%\com.phinbits.sysbeat\prefs.json`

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
