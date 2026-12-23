# `jacket.toml` in the editor

`jailsp` treats `jacket.toml` as one of your source files: it checks it as you type, completes its keys and paths, describes them on hover and shows where each dependency is pinned. VS Code and the Neovim plugin send it those buffers with no setup.

## Checking and completion

An error appears on the key or value for TOML that doesn't parse, a value of the wrong type, an unknown key (with the nearest known one suggested) and anything the `[lint]` check rejects, each with source `jacket` and code `config`.

Completion offers table names inside a `[header]`, the keys not yet written in the table the cursor is in, and the keys of an inline table. Inside a string it completes paths that suit the key: `.jai` files for `[project] entry`, folders for `import-path`, `[test] paths` and `[dependencies.*] path`, and folders holding a `module.jai` for `[package] module`. Hovering a key or table gives its description.

At the end of each `[dependencies]` entry there's a hint about its version:

- `pinned v1.2.0` is the tag of the submodule commit you have checked out, or its hash if it has none.
- `v1.4.0 available` is the newest release that the entry's range and `min-release-age` accept, shown when it's newer than the pin.
- `v1.5.0 in 3d` is a newer release still inside the release-age window, with the time left.
- `can't check for updates` comes with the reason, such as a missing `git` or `curl`, or a remote that didn't answer.

The hints need `git` and `curl`, and read `JACKET_FORGE_API`, `GITHUB_TOKEN` and `GITLAB_TOKEN` the way `jacket dep` does. The browser playground has neither program and shows no hints.

## A file that doesn't parse

A `jacket.toml` with a problem gives no settings at all, so `jailsp` reports the problem and holds back whatever depends on the settings in the Jai files under it: type errors, unreachable code and lints. Syntax errors stay. Hover, completion and navigation carry on with what the folder implies, as if `[project]` were empty, and the other diagnostics return once you fix the file and save it. If the broken file isn't open there is nowhere to show the error, so the server sends it once as a message instead.

Diagnostics in the file itself update as you type. Their effect on your Jai files waits for the save, or for the file watcher to notice.
