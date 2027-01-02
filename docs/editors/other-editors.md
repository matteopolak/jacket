# Helix and other editors

[`jailsp`](language-server.md) speaks standard LSP, so an editor with no Jai package of its own can still use it. It has to be on `PATH`, which a [normal install](../tools/install.md) takes care of.

## Helix

Helix takes a new language from `~/.config/helix/languages.toml`, or from `.helix/languages.toml` inside one project:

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

`hx --health jai` should then show `jailsp` with a tick. Diagnostics, hover, completion, go to definition, rename, code actions, inlay hints and formatting all come from the server. Highlighting doesn't: there are no Jai queries for Helix, so files open uncoloured.

## Zed

Zed has an extension of its own, which brings a Tree-sitter grammar and therefore highlighting. See [Zed](zed-extension.md).

## Other editors

Point the editor's LSP client at `jailsp` for files ending in `.jai`, with the folder that holds `jacket.toml` as the root. The server talks over standard input and output and needs no arguments.
