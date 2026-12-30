---
name: sysbeat-plugin
description: >
  Use this skill to show something of the user's own in Sysbeat, the menu bar and taskbar system
  monitor, or to change one of its plugins: a new gauge from a script or API (credit, quota, build
  state), a second Claude or Codex account, another label or color. Activate for "show X in my menu
  bar".
---

# Sysbeat plugins

A plugin is a folder with a `plugin.json` that names a command, which prints one line of JSON. Read
[references/format.md](references/format.md) before you write or change one.

## First: does a setting already do it?

These need no plugin. Tell the user where to click, in the app's settings (the gear):

| Wanted | Where |
| --- | --- |
| Another label, such as "CC" for "CLD" | The module's page, "Label" (up to 6 characters, while a file's `label` has up to 4). With several limits, on each limit's page |
| Another color, or what the gauge consists of | The module's or limit's "Style" |
| An alert | "Alert at" on the module's or limit's page |
| Checking less or more often | "Check every" on a plugin's page |
| Which limits show, and their order | The switches on the module's page, and drag to order |

## Rules

- **Never turn a plugin on for the user**, and never write to Sysbeat's settings file (`prefs.json`).
  The user reads the command and turns it on.
- **Never put a key or token** into `plugin.json`, a script, a command line or any output. The script
  reads it from where it already is. Ask the user where that is: an environment variable, the system's
  keychain, or a tool's own file. Pass it on through standard input, not as an argument, which other
  programs can see:

  ```sh
  printf 'header = "Authorization: Bearer %s"\n' "$KEY" | curl -sS -K - "$URL"
  ```

- An app started from the Finder, at login or from the Windows Start menu doesn't have the variables
  that a shell profile sets. Have the script read the keychain or a file that holds the key instead.
  On Windows, a variable set for the user in the system settings does work, once Sysbeat has restarted.
- `check` and Sysbeat both run the command with all the user's rights. Read a plugin that you didn't
  write, its script included, before you check it.
- Choose an `interval` that the service's rate limit allows. When you don't know it, take 300 seconds
  or more for anything over the network.
- Each `check` of a `sysbeat usage` command asks the account. So run it once in step 5, leave out step 6,
  and wait 5 minutes before another one.

## Steps

1. **Find the program.** On macOS it is `/Applications/Sysbeat.app/Contents/MacOS/sysbeat`. If it isn't
   there:

   ```sh
   mdfind "kMDItemCFBundleIdentifier == 'dev.sysbeat.app'"
   ```

   On Windows it is `sysbeat.exe`, wherever the user keeps it: ask. Then make sure that it has `check`,
   because an older version starts the app instead:

   ```sh
   grep -aq "variables that this check had" /Applications/Sysbeat.app/Contents/MacOS/sysbeat && echo "has check"
   ```

   In PowerShell: `Select-String -Quiet "variables that this check had" <sysbeat.exe>`. Without
   `check`, ask the user to update Sysbeat.
2. **Find the plugins folder**: `~/Library/Application Support/Sysbeat/plugins` on macOS,
   `%APPDATA%\Sysbeat\plugins` on Windows. See what is there, and change an existing plugin instead of
   overwriting it.
3. **Pick the kind.**
   - To change a bundled module (`claude`, `agy`, `codex`, `opencode-go`), such as to add an account,
     use `based_on` in a folder of that name, with only the keys that differ. Never copy the bundled
     file.
   - Accounts go in `instances`, the usual one included, as under
     [Another account](references/format.md#another-account). Each instance is a new module with a page
     and a switch of its own, off until the user turns it on, and settings of the module without
     instances don't carry over. Say both.
   - For anything else, make a new folder with a `plugin.json` and its script.
4. **Write it.** A script named in `command` as `./name.sh` needs `chmod +x`. It starts in the plugin's
   folder. If it needs a tool such as `jq`, see that it is installed. When it fails, it can print
   `{"detail": "why"}`, which the app shows.
5. **Check it**, and fix until it says `OK` and no warning is left that you didn't mean:

   ```sh
   /Applications/Sysbeat.app/Contents/MacOS/sysbeat check "$HOME/Library/Application Support/Sysbeat/plugins/<name>"
   ```

   On Windows, pipe it, or nothing is printed:
   `& "<sysbeat.exe>" check "$env:APPDATA\Sysbeat\plugins\<name>" | Write-Output`.
6. **Check it as the app runs it** (macOS), without your shell's variables and `PATH`:

   ```sh
   env -i HOME="$HOME" PATH=/usr/bin:/bin:/usr/sbin:/sbin /Applications/Sysbeat.app/Contents/MacOS/sysbeat check "$HOME/Library/Application Support/Sysbeat/plugins/<name>"
   ```

   `check` uses the default of each option. Run the script yourself with `SYSBEAT_OPTION_<ID>` set for the
   other choices.
7. **Hand over.** Tell the user what the command does and what it reads and contacts, and to open
   Settings, then Plugins, then its name, look at the command and turn it on. If you changed the command
   of a plugin that was on, it is off again. If you changed only the script, say so: Sysbeat doesn't
   notice that.
