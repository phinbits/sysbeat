# Network requests

Sysbeat sends nothing about you anywhere. With the network panel open, and only then, it makes two
requests, and each has a switch in the network settings:

- `checkip.amazonaws.com` tells your public IP.
- A connection to `1.1.1.1` measures the latency.

The AI usage modules ask for your usage only if you turn them on, and only while one is shown, has an
alert, is set to "Read: Always" or is [used by a plugin](../skills/sysbeat-plugin/references/format.md#using-other-modules) that is needed. So with a
gauge in sight they ask in the background.

- Claude, Codex and Antigravity are asked through their own programs, which contact Anthropic, OpenAI
  and Google. Those programs may make other requests of their own.
- For OpenCode Go, the system's `curl` sends your key to `opencode.ai`.

For a [plugin](plugins.md#from-github), GitHub is asked only when you press "Add" or "Update", through the
system's `curl` and without any login. Plugins that you turned on make whatever requests they like.

A release of Sysbeat also looks for a newer one on GitHub: when you open it, at most once a day, and when
you press "Check now". "Check for updates", under "Updates" in the settings, turns the first off. Nothing
is installed until you press "Update", and only a file that matches the release's signed list. A build of
your own has no updates.
