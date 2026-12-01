# Update notice

`jacket` and `jailsp` tell you when a newer release exists. Neither waits for the network: a background process looks the release up and writes the answer to a small cache file, and the next command or editor session reads it.

```text
note: jacket 0.43.0 is available (you have 0.42.0); run `jacket upgrade`
```

## When it shows

- `jacket` prints the note on standard error after the command ends (a command that would otherwise replace itself with a tool, such as `jacket build`, waits for the tool instead, so the note still comes last; `jacket run` prints it before starting your program).
- At most once a day for each release. A newer release is shown again at once.
- `jailsp` sends one message per editor session when the editor initializes it (see [In editors](#in-editors)).

Nothing is checked or shown when `CI` is set, `JACKET_NO_UPDATE_CHECK` is set to anything non-empty, or (for `jacket`) standard error is not a terminal. `jacket upgrade`, `jacket lsp`, `jacket completions` and the internal commands never check.

## Turning the notice off

| Variable | Effect |
| --- | --- |
| `JACKET_NO_UPDATE_CHECK` | Any non-empty value turns the check and the note off in `jacket` and `jailsp`. |
| `CI` | Same, for CI services. |
| `GITHUB_TOKEN` | Sent with the lookup to lift GitHub's rate limit. |
| `XDG_CACHE_HOME`, `LOCALAPPDATA` | Where the cache file lives. |

## The cache file

`jacket/update-check` in the user cache folder (`~/Library/Caches` on macOS, `$XDG_CACHE_HOME` or `~/.cache` on Linux, `%LOCALAPPDATA%` on Windows):

```text
latest=0.43.0       # newest release the last lookup found
checked=1767225600  # when the last lookup ended, successful or not (Unix seconds)
shown=0.43.0        # the release the note was last shown for
shown_at=1767225700
```

When `checked` is older than six hours, the command starts `jacket internal-update-check` detached (no streams, its own process group) and carries on. That process asks GitHub for the latest release through `curl`, like `jacket upgrade`: it honours `HTTPS_PROXY` and sends `GITHUB_TOKEN` to the API when set. It makes one attempt with a 20 second limit.

A failed lookup says nothing. It records the time it tried and keeps the release it knew, so the next attempt is after the interval, not at the next command. A missing or damaged file is the same as never having looked. Delete the file to force a lookup.

## In editors

`jailsp` reads the same cache when it initializes and starts the same background lookup when it is old. A newer release then reaches the editor one of two ways:

- By default, one `window/showMessage` of type Info with the text above (without `note:`).
- When `initializationOptions.handlesUpdates` is `true`, no message. `jailsp` sends the notification `jai/updateAvailable` with `{ "latest": "0.43.0", "current": "0.42.0", "message": "..." }` and the editor words it.

The VS Code extension and the Neovim plugin set `handlesUpdates`, because `jacket upgrade` is the wrong advice for a toolchain they downloaded: that one is the release the editor plugin pins, so it moves with the plugin. For a toolchain from `PATH` or a setting they show `jailsp`'s text; for the downloaded one they say to update the extension or plugin. Both show a release once per session. This keeps one source (the cache `jailsp` reads) and puts the wording where the install method is known, with no cache parsing in TypeScript or Lua.

## Changing it

- Intervals, the file format and the rule for when to look or speak: `crates/jacket-config/src/update.rs` (`CHECK_INTERVAL`, `NOTICE_INTERVAL`, `plan`). Both tools use `plan`, so they cannot disagree.
- `jacket`: `crates/jacket/src/update.rs` (before and after a command, the hidden `internal-update-check`); the lookup is `upgrade::latest_version`, which takes the same `Source` trait `jacket upgrade`'s tests fake, so no test reaches the network.
- `jailsp`: `JsonSession::set_update_check` takes the check as a closure; `main.rs` supplies the real one and tests supply a fake.
- A second writer is not locked: the lookup re-reads the file before writing, so the worst a race does is repeat a note.
- The lookup needs `curl` (a missing `curl` is a failed lookup) and GitHub's releases API; `jacket_config::update` is shared by `jacket` and `jailsp`.
