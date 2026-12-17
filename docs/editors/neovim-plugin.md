# Neovim plugin

`editors/nvim/` is the Neovim 0.11+ plugin for Jai. It gives you the [`jailsp`](language-server.md) language server, `jaifmt` formatting, a Vim syntax file, a `:Jai` command and a toolchain downloader. It mirrors the [VS Code extension](vscode-extension.md). Install steps and settings are in [`editors/nvim/README.md`](../../editors/nvim/README.md).

```lua
require('jai').setup({
  stdlib = { path = '/path/to/stdlib', prelude = 'Base.jai' },  -- optional
})
```

## What you get

- **Language server.** `lsp/jailsp.lua` configures `jailsp`. `plugin/jai.lua` enables it with `vim.lsp.enable('jailsp')` unless `lsp.enable = false`. It also attaches to `jacket.toml` buffers, but not to other TOML files.
- **Formatting.** Jai files are formatted on save with `jaifmt`.
- **Syntax.** `syntax/jai.vim` is the fallback under semantic tokens.
- **`:Jai` command.**
  - `fix` asks for `source.fixAll.jailint`.
  - `lint` runs `jailint` into the quickfix list.
  - `expand`, `polymorphs` and `costs`.
  - `run`, `build`, `check`, `install` and `restart`.
- **Generated code.** When a build metaprogram generates code (`add_build_string`), definitions and related notes can point into it. The plugin opens that code in a read-only buffer.
- **Updates.** A newer release shows a notice. For a toolchain from `PATH` or `server.path` it tells you to run `jacket upgrade`. For the downloaded toolchain it says to update the plugin ([update notice](../tools/update-notice.md#in-editors)).
- **Compile-time limits.** The `compile_time.*` settings go to `jailsp`, like the VS Code `jacket.compileTime.*` settings. `jai/compileTimeLimit` notices are shown ([limits](../tools/compile-time-limits.md)).
- **Notes' places.** `jailsp` publishes each place a diagnostic's note points to as a hint with `data.related` (see [the language server](../maintainers/compiler/language-server.md#diagnostics-notes)). `lua/jai/related.lua` undercurls them in `JaiRelatedDiagnostic` on `DiagnosticChanged`; `diagnostics.underline_related = false` turns it off.
- **Trust.** `trusted` (default `true`) is sent to `jailsp` and gates `:Jai run`, `build` and `check` ([workspace trust](workspace-trust.md)).

## Requirements

Neovim 0.11+, `curl` and `tar` for `:Jai install`, `sha256sum`, `shasum` or `openssl` on Unix, and the toolchain binaries. No Lua dependencies.
