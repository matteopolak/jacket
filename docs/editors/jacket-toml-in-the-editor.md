# `jacket.toml` in the editor

`jailsp` checks an open `jacket.toml`, completes its keys and paths, describes them on hover and shows where each dependency is pinned. VS Code sends `jacket.toml` buffers to the server through its document selector. Neovim does it through `filetypes` and `root_dir` in `lsp/jailsp.lua`.

## What the editor shows

- **Problems.** An error appears on the key or value for each of these:
  - TOML that does not read
  - a value of the wrong type
  - a key the schema does not know, with the nearest known one
  - anything the `[lint]` check rejects

  Each has source `jacket` and code `config`. They update as you type.
- **Completion.**
  - Table names in a `[header]`.
  - The keys of the table the cursor is in. Keys already written are left out, and a key on an empty line gets ` = `.
  - The keys of an inline table.
  - Inside a string, paths: `[project] entry` offers `.jai` files, `import-path` and `[test] paths` offer folders, `[package] module` offers folders that hold a `module.jai`, and `[dependencies.*] path` offers folders.
- **Hover.** The description of the key or table under the cursor.
- **Dependency hints.** At the end of each `[dependencies]` entry:
  - `pinned v1.2.0`: the tag of the checked-out submodule commit, else its hash.
  - `v1.4.0 available`: the newest release that the entry's range and `min-release-age` accept, when it is newer than the pin.
  - `v1.5.0 in 3d`: a newer release that is still inside the release-age window, with the wait left.
  - `can't check for updates`, with the reason: `git` or `curl` is missing, or the remote did not answer.

## A file that does not read

A `jacket.toml` with a problem gives no settings. `jailsp` publishes the problem and stops publishing what depends on the settings for the Jai files under it: type errors, unreachable code and lints. Syntax errors stay.

Hover, completion and navigation keep working with the entries the folder would infer, as if `[project]` were empty. Fixing the file and saving it brings the diagnostics back.

A file that is not open in the editor cannot show its problem, so the server sends it once as a `window/showMessage`.

Edits to an open file update its own diagnostics at once. What the Jai files show waits for the save or the file watcher.

## Dependency hints without network access

Hints need `git` and `curl`. The `dependency-hints` feature of `jai-language-server` is on by default. `jai-wasm` turns it off because the browser has neither. `JACKET_FORGE_API`, `GITHUB_TOKEN` and `GITLAB_TOKEN` are read as `jacket dep` reads them.
