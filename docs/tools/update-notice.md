# Update notice

`jacket` and `jailsp` tell you when there's a newer release, and neither makes you wait on the network for it: a background process looks the release up and leaves the answer in a small cache file, which the next command or editor session reads.

```text
  update     jacket 0.43.0 is available (you have 0.42.0); run `jacket upgrade`
```

`jacket` prints this on standard error after a command has finished, even for one like `jacket build` that would otherwise hand the process over to another tool, though `jacket run` prints it before starting your program. You see it at most once a day for each release, and straight away when a newer one appears. `jailsp` says it once per editor session.

Nothing is looked up or shown when `CI` is set, when `JACKET_NO_UPDATE_CHECK` is set to anything, or, for `jacket`, when standard error isn't a terminal. `jacket upgrade`, `jacket lsp`, `jacket completions` and the internal commands never check.

## The cache file

The file is `jacket/update-check` in your cache folder: `~/Library/Caches` on macOS, `$XDG_CACHE_HOME` or `~/.cache` on Linux and `%LOCALAPPDATA%` on Windows.

```text
latest=0.43.0       # newest release the last lookup found
checked=1767225600  # when the last lookup ended, successful or not (Unix seconds)
shown=0.43.0        # the release the note was last shown for
shown_at=1767225700
```

Once `checked` is more than six hours old, the next command starts `jacket internal-update-check` as a detached process and carries on. That process asks GitHub for the latest release through `curl`, as `jacket upgrade` does, honouring `HTTPS_PROXY` and sending `GITHUB_TOKEN`, if set, to lift the rate limit. It makes one attempt with 20 seconds to finish. A failure says nothing: it records when it tried and keeps the release it already knew about, so the next attempt waits its six hours too. Delete the file to force a lookup.

## In editors

`jailsp` reads the same file when it starts and begins the same lookup if it's stale. By default a newer release arrives as one `window/showMessage` of type Info with the line above, without the `note:`. An editor that sets `initializationOptions.handlesUpdates` gets the notification `jai/updateAvailable` with `{ "latest": "0.43.0", "current": "0.42.0", "message": "..." }` instead, and words it itself.

The VS Code extension and the Neovim plugin do that, because `jacket upgrade` is the wrong advice for a toolchain they downloaded: that one is pinned by the plugin and moves when the plugin does. So they show the server's text for a toolchain from `PATH` or a setting, and tell you to update the plugin for a downloaded one.
