# Plugins

A plugin adds modules, styles for the [default style](settings.md#default-style), or both. It is a folder with a
`sysbeat.json` that names a command, which prints what to show. "Plugins" in the settings lists all of
them, the AI usage ones too, and the settings page itself lists only the modules that are on.

**A plugin runs with all your rights**, so only turn on those you trust. Every module that doesn't come
with Sysbeat is off at first. When you turn it on, a page shows where it is from and the whole command
it runs, and only "Turn on" there starts it. If the command changes, it is off and asks again. Styles
run nothing.

## From GitHub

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

[Sharing a plugin](../skills/sysbeat-plugin/references/format.md#sharing-a-plugin) says what a repo needs.

## Your own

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

[The plugin format](../skills/sysbeat-plugin/references/format.md) has all keys, what a command prints,
and `sysbeat check`, which tries a plugin without the app.

## Writing one with an AI agent

The [sysbeat-plugin skill](../skills/sysbeat-plugin/SKILL.md) teaches Claude Code, Codex, OpenCode and
other agents to write and change plugins. Install it with the
[`skills`](https://github.com/vercel-labs/skills) command, adding `-g` for all your projects:

```sh
npx skills add phinbits/sysbeat
```
