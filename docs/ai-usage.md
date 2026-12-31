# AI usage

These modules come with the app and are off until you turn them on. One is listed only when its tool
is found. The panel shows every limit, in percent used, and when it resets. Each limit is a gauge of
its own, see [Limits](settings.md#limits), so you can show only your session, only your week, or both and differently.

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

## Multiple accounts

"Customize" on the module's own settings page (Settings, then Plugins, then its name) makes a
`sysbeat.json` of your own in your plugins folder, and opens that folder. All it says is which built-in
plugin it is [based on](../skills/sysbeat-plugin/references/format.md#based-on-a-bundled-plugin), so it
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
