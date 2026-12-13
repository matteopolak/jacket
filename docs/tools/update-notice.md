# Update notice

`jacket` and `jailsp` tell you when a newer release exists. Neither waits for the network. A background process looks the release up and writes the answer to a small cache file. The next command or editor session reads it.

```text
  update     jacket 0.43.0 is available (you have 0.42.0); run `jacket upgrade`
```

## When it shows

- `jacket` prints the note on standard error after the command ends. A command that would otherwise replace itself with a tool, such as `jacket build`, waits for the tool instead, so the note still comes last. `jacket run` prints the note before starting your program.
- It shows at most once a day for each release. A newer release is shown again at once.
- `jailsp` sends one message per editor session when the editor initializes it (see [In editors](#in-editors)).

Nothing is checked or shown in these cases:

- `CI` is set.
- `JACKET_NO_UPDATE_CHECK` is set to anything non-empty.
- For `jacket`, standard error is not a terminal.

`jacket upgrade`, `jacket lsp`, `jacket completions` and the internal commands never check.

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

When `checked` is older than six hours, the command starts `jacket internal-update-check` detached, with no streams and its own process group, and carries on. That process asks GitHub for the latest release through `curl`, like `jacket upgrade`. It honours `HTTPS_PROXY` and sends `GITHUB_TOKEN` to the API when that is set. It makes one attempt with a 20 second limit.

A failed lookup says nothing. It records the time it tried and keeps the release it knew, so the next attempt comes after the interval, not at the next command. A missing or damaged file is the same as never having looked. Delete the file to force a lookup.

## In editors

`jailsp` reads the same cache when it initializes and starts the same background lookup when it is old. A newer release then reaches the editor one of two ways:

- By default, one `window/showMessage` of type Info with the text above (without `note:`).
- When `initializationOptions.handlesUpdates` is `true`, no message. `jailsp` sends the notification `jai/updateAvailable` with `{ "latest": "0.43.0", "current": "0.42.0", "message": "..." }` and the editor words it.

The VS Code extension and the Neovim plugin set `handlesUpdates`. `jacket upgrade` is the wrong advice for a toolchain they downloaded, because that toolchain is the release the editor plugin pins and moves with the plugin.

- For a toolchain from `PATH` or a setting, they show `jailsp`'s text.
- For the downloaded toolchain, they say to update the extension or plugin.
- Both show a release once per session.

This keeps one source, the cache `jailsp` reads, and puts the wording where the install method is known. No TypeScript or Lua parses the cache.

## Changing it

- Intervals, the file format and the rule for when to look or speak are in `crates/jacket-config/src/update.rs` (`CHECK_INTERVAL`, `NOTICE_INTERVAL`, `plan`). Both tools use `plan`, so they cannot disagree.
- `jacket`: `crates/jacket/src/update.rs` runs the check before and after a command, and holds the hidden `internal-update-check`. The lookup is `upgrade::latest_version`. It takes the same `Source` trait that `jacket upgrade`'s tests fake, so no test reaches the network.
- `jailsp`: `JsonSession::set_update_check` takes the check as a closure; `main.rs` supplies the real one and tests supply a fake.
- A second writer is not locked. The lookup re-reads the file before writing, so the worst a race does is repeat a note.
- The lookup needs `curl` and GitHub's releases API. A missing `curl` is a failed lookup. `jacket_config::update` is shared by `jacket` and `jailsp`.
