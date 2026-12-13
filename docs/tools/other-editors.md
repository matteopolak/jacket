# Helix and Zed

[`jailsp`](../compiler/language-server.md) speaks standard LSP, so editors without a Jai package can still use it. `jailsp` must be on `PATH`, as it is after a [normal install](releases.md).

## Helix

Add the server and a `jai` language to `~/.config/helix/languages.toml`, or to `.helix/languages.toml` in a project.

```toml
[language-server.jailsp]
command = "jailsp"

[[language]]
name = "jai"
scope = "source.jai"
file-types = ["jai"]
roots = ["jacket.toml"]
comment-token = "//"
indent = { tab-width = 4, unit = "    " }
language-servers = ["jailsp"]
```

Helix has no Jai Tree-sitter grammar, so files are not highlighted by Helix itself. Diagnostics, hover, completion, go to definition, rename, code actions, inlay hints and formatting come from `jailsp`. Check the setup with `hx --health jai`.

## Zed

There is no Zed extension yet, so Zed does not open `.jai` files as Jai or start `jailsp`. Use [VS Code](vscode-extension.md), [Neovim](neovim-plugin.md) or [Emacs](emacs.md) for editor integration.
