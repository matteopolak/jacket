# Neovim plugin

`editors/nvim/` is the Jai plugin for Neovim 0.11 and newer. It sets up the [`jailsp`](language-server.md) language server (set `lsp.enable = false` if you start the server yourself), formats with `jaifmt`, adds a `:Jai` command and can download the toolchain for you, much as the [VS Code extension](vscode-extension.md) does. How to install it and every setting are in [its README](../../editors/nvim/README.md).

No configuration is needed: once installed, the plugin enables the server for `.jai` files. Call `setup` to change something, for instance to use a standard library of your own:

```lua
require('jai').setup({
  stdlib = { path = '/path/to/stdlib', prelude = 'Base.jai' },
})
```

## In the editor

The server's diagnostics, hover, completion and the rest arrive through Neovim's built-in LSP client, and the plugin also attaches it to `jacket.toml` buffers, though to no other TOML file. Semantic tokens colour the code, with `syntax/jai.vim` underneath for when there are none. Jai files are formatted on save if you set `format_on_save`, and `:Jai format` does it on request.

`:Jai` also has `fix`, which applies `jailint`'s safe fixes, and `lint`, which puts its findings for the whole project in the quickfix list. `expand`, `polymorphs` and `costs` ask the server what an `#insert` or `#run` produced, which instances a polymorphic procedure has and which compile-time code is slowest. `run`, `build` and `check` open `jaic` in a terminal split, and `install` and `restart` look after the toolchain and the server.

A diagnostic often points at more than one place, such as the call that instantiated the procedure with the error in it, and those other places get an undercurl of their own in the `JaiRelatedDiagnostic` highlight. Set `diagnostics.underline_related = false` if you'd rather not have it. When a build metaprogram generates code with `add_build_string`, going to a definition in it opens that code in a read-only buffer.

The `compile_time.*` settings bound what the server will run while it checks ([limits](../tools/compile-time-limits.md)), and the plugin tells you when one has stopped something. `trusted`, which is on by default, decides whether compile-time code runs at all and whether `:Jai run`, `build` and `check` are allowed, so turn it off for code you haven't read ([workspace trust](workspace-trust.md)). A newer release shows a notice saying to run `jacket upgrade`, or to update the plugin if the toolchain is one it downloaded ([update notice](../tools/update-notice.md#in-editors)).

## Neovim 0.11

One thing works less well before 0.12. Neovim 0.11 doesn't let the server ask it to fetch diagnostics again, so when an edit in one file breaks or fixes another, the other file's diagnostics stay as they were until you edit that one.

## Requirements

Neovim 0.11 or newer and the toolchain. `:Jai install` also needs `curl`, `tar` and, on Unix, one of `sha256sum`, `shasum` or `openssl`. There are no Lua dependencies.
