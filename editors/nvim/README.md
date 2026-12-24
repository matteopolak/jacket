# jacket.nvim

> [!NOTE]
> This project is unofficial and is not affiliated with or endorsed by Thekla, Inc. or the official Jai project.

Neovim support for Jai from [Jacket](https://github.com/matteopolak/jacket): the `jailsp` language server (diagnostics with `jailint` lints and quick fixes, hover, completion, go to definition, semantic tokens, doc-comment links), `jaifmt` formatting, a Vim syntax file, and a command that downloads the toolchain. Needs Neovim 0.11 or newer.

This directory is mirrored to [matteopolak/jacket.nvim](https://github.com/matteopolak/jacket.nvim) on every release. Install from there, or use a checkout of the jacket repository.

## Install

With `vim.pack` (Neovim 0.12+):

```lua
vim.pack.add({ 'https://github.com/matteopolak/jacket.nvim' })
require('jai').setup({}) -- optional
```

With [lazy.nvim](https://github.com/folke/lazy.nvim):

```lua
{
  'matteopolak/jacket.nvim',
  ft = 'jai',
  opts = {}, -- optional; see Settings
}
```

By hand, as a package:

```sh
git clone https://github.com/matteopolak/jacket.nvim ~/.local/share/nvim/site/pack/jai/start/jacket.nvim
```

Or from a checkout of the jacket repository, in `init.lua`:

```lua
vim.opt.rtp:append('/path/to/jai/editors/nvim')
```

The plugin enables the server itself (`vim.lsp.enable('jailsp')`), so nothing else is needed. A checkout of the repository downloads the toolchain of the version in `lua/jai/version.lua`, which can be older than the checkout; set `toolchain.version` or put `jailsp` on `PATH` to use another.

### Only the language server

Without the plugin, a minimal setup is:

```lua
vim.filetype.add({ extension = { jai = 'jai' } })
vim.lsp.config('jailsp', {
  cmd = { 'jailsp' },
  filetypes = { 'jai', 'toml' },
  root_dir = function(bufnr, on_dir)
    local toml = vim.bo[bufnr].filetype == 'toml'
    if toml and vim.fs.basename(vim.api.nvim_buf_get_name(bufnr)) ~= 'jacket.toml' then
      return
    end
    on_dir(vim.fs.root(bufnr, { 'jacket.toml', '.git' }))
  end,
})
vim.lsp.enable('jailsp')
```

`jailsp` also reads `jacket.toml` buffers: it reports their problems and completes keys and paths. `jailsp` needs `file://` documents and a stdlib: it finds `stdlib/` next to its executable, or from `JAIC_STDLIB` (`cmd_env = { JAIC_STDLIB = '/path/to/stdlib' }`). The plugin does not use nvim-lspconfig, so the two do not conflict; nvim-lspconfig has no `jailsp` config as of writing, so the snippet above is what to use there as well.

## The toolchain

The plugin looks for each tool (`jailsp`, `jaic`, `jaifmt`, `jailint`, `jacket`) in this order and uses the first match:

1. the setting (`server.path`, `compiler.path`, `formatter.path`); a path that does not exist is an error, not a fallback;
2. `PATH`;
3. next to `jaic` (from `compiler.path` or `PATH`);
4. the toolchain downloaded by `:Jai install`, in `stdpath('data')/jai/<version>`.

When no `jailsp` is found, the plugin asks once per session whether to download the toolchain (`toolchain.auto_download = 'prompt'`); `'always'` downloads without asking and `'never'` only prints how to install it. `:Jai install` downloads the release that matches the plugin's version from GitHub with `curl`, checks its SHA-256 (the `toolchain-manifest.json` shipped with the plugin, else the release's own), and unpacks it with `tar`. It installs `jaic`, `jailsp`, `jailint`, `jaifmt`, `jacket` and the stdlib; an archive that lacks a tool is refused. Older downloaded versions are removed.

## Settings

All optional. Either `require('jai').setup({ ... })` or a `vim.g.jai = { ... }` table set before the plugin loads (`setup()` wins):

| Setting | Default | Meaning |
| --- | --- | --- |
| `server.path` | `''` | Path to `jailsp` |
| `compiler.path` | `''` | Path to `jaic` (for `:Jai run`, `build`, `check`) |
| `formatter.path` | `''` | Path to `jaifmt` |
| `stdlib.path` | `''` | Standard library folder, passed as `JAIC_STDLIB` |
| `stdlib.prelude` | `''` | Prelude file, passed as `JAIC_PRELUDE`; relative to stdlib or absolute |
| `toolchain.auto_download` | `'prompt'` | `'prompt'`, `'always'` or `'never'` |
| `toolchain.version` | `''` | Toolchain version to download; empty is the plugin's version |
| `completion.auto_import` | `true` | Complete names the file cannot see yet and add the `#import` |
| `completion.call_snippets` | `'addParentheses'` | What accepting a procedure inserts: `'addParentheses'` (`name($0)`, `name()` without parameters), `'fillArguments'` (a placeholder per required parameter) or `'none'` |
| `inlay_hints.closing_brace_min_lines` | `25` | Show `// name` after the closing brace of a procedure, struct or enum this many lines long; `0` turns it off |
| `run.arguments` | `{}` | Extra `jaic` arguments, e.g. `{ '-O2' }` |
| `compile_time.evaluation_budget` | `100000000` | Steps (loop iterations and calls) one top-level compile-time evaluation (`#run` and so on) may run before it is stopped; `0` for no limit |
| `compile_time.check_time_limit` | `0` | Seconds a whole check may take before the results are partial; `0` for no limit |
| `compile_time.cost_lens_steps` | `1000000` | Evaluations of at least this many steps get a cost code lens |
| `trusted` | `true` | Set `false` for code you did not write: `jailsp` runs no `#run`, build metaprogram or computed `#insert`, and `:Jai run`, `build` and `check` are off (see [workspace trust](../../docs/editors/workspace-trust.md)) |
| `format_on_save` | `false` | Format with `jaifmt` before writing |
| `lsp.enable` | `true` | Call `vim.lsp.enable('jailsp')` when the plugin loads |
| `diagnostics.underline_related` | `true` | Undercurl each place a diagnostic's note points to, such as the call that instantiated a procedure with an error, in the `JaiRelatedDiagnostic` highlight (green, `DiagnosticOk`'s colour, unless you set it) |

`trusted = false` reaches the server as `initializationOptions.trusted`; changing it with `setup()` later sends `workspace/didChangeConfiguration`, so a running server switches (and re-analyses) at once. Neovim has no workspace-trust prompt of its own for this; set it per project, for example from a trusted `.nvim.lua`, or start with `vim.g.jai = { trusted = false }` and call `require('jai').setup({ trusted = true })` once you have read the code.

The `compile_time` settings reach the server as `initializationOptions.compileTime` and `workspace/didChangeConfiguration`, so `setup()` takes effect on a running server. They belong to you, not to a project: nothing in `jacket.toml` sets them. When a limit stops code, `jailsp` sends `jai/compileTimeLimit` and the plugin shows a warning with the place and the setting to raise (once per place until you next write a buffer); `:Jai costs` lists what is slow.

`completion.auto_import` and `completion.call_snippets` reach the server as its initialization options and `workspace/didChangeConfiguration`, as in the VS Code extension. Change the server's client settings per project with `vim.lsp.config('jailsp', { ... })`; it is merged over `lsp/jailsp.lua`.

## Commands

`:Jai <subcommand>` (tab-completes):

| Subcommand | Does |
| --- | --- |
| `install` / `update` | Download the toolchain and restart the server |
| `restart` | Restart `jailsp` |
| `fix` | Apply `jailint`'s safe fixes to the buffer (`source.fixAll.jailint`) |
| `lint` | Run `jailint` over the project into the quickfix list |
| `format` | Format the buffer with `jaifmt` |
| `expand` | Show the code generated by the `#insert`, `#run` or macro call under the cursor |
| `polymorphs` | List the instances of the polymorphic procedure under the cursor |
| `costs` | List the program's compile-time evaluations (`#run` and so on) by steps run and time, costliest first |
| `run`, `build`, `check` | `jaic <file>` (with `-interp` for `run` and `-check` for `check`) in a terminal split |
| `health` | `:checkhealth jai` |

`:Jai format` and `format_on_save` run `jaifmt` and change only the lines that differ. `vim.lsp.buf.format()` works too, through `jailsp`, which runs the same formatter. Quick fixes and the rest of the LSP features work through the usual `vim.lsp.buf.*` functions and Neovim's default mappings.

## Debugging

`jaic` writes DWARF, so any lldb front end works. With [nvim-dap](https://github.com/mfussenegger/nvim-dap) and `lldb-dap` (from LLVM) on `PATH`:

```lua
local dap = require("dap")
dap.adapters.lldb = { type = "executable", command = "lldb-dap", name = "lldb" }
dap.configurations.jai = {
  {
    name = "Build and debug the current file",
    type = "lldb",
    request = "launch",
    program = function()
      local file = vim.fn.expand("%:p")
      local program = vim.fn.fnamemodify(file, ":r")
      local out = vim.fn.system({ "jaic", file, "-O0", "-exe", program })
      assert(vim.v.shell_error == 0, out)
      return program
    end,
    cwd = "${workspaceFolder}",
  },
}
```

## Highlighting

`syntax/jai.vim` highlights keywords, directives, notes, strings (including `#string END` here-strings), numbers and comments; the server's semantic tokens are drawn over it. For tree-sitter, [constantitus/tree-sitter-jai](https://github.com/constantitus/tree-sitter-jai) is a Jai grammar that was updated recently; this plugin neither bundles it nor has been tested with it.

## Indentation

`indent/jai.vim` indents as `jaifmt` does, so `o`, `==` and `gg=G` agree with it: statements, `case` lines and braces go where `jaifmt` puts them, a new line inside a bracket lines up after the opener (or one level in when nothing follows it), and a line that `=` re-indents keeps its place against the line it continues. Here-strings, `#asm` bodies and `// jaifmt: off` regions are left as they are.

## `:checkhealth jai`

Reports the Neovim version, which of `jailsp`, `jaic`, `jaifmt`, `jailint` and `jacket` were found (where, and their versions), whether `jailsp` is enabled, and the clients attached.

## Tests

```sh
cd editors/nvim
MINI_TEST_DIR=$(python3 ../../tools/dev/fetch_mini_test.py) JAILSP=/path/to/jailsp nvim --headless --clean -u tests/minimal_init.lua -c 'luafile tests/run.lua'
```

Without `JAILSP` the end-to-end spec is skipped. From the repository root, `just nvim-test` builds `jailsp` and runs everything. More in [docs/editors/neovim-plugin.md](../../docs/editors/neovim-plugin.md).

## Publishing the mirror (maintainers)

The `neovim` job of `.github/workflows/release.yml` pushes this directory to `matteopolak/jacket.nvim` and tags it `vX.Y.Z`. It authenticates with an SSH deploy key: add the public key to `jacket.nvim` as a deploy key with write access and the private key to the jai repository as the secret `NVIM_MIRROR_DEPLOY_KEY`. Without the secret the job skips.

## Licence

MIT OR Apache-2.0, at your option (`LICENSE.md`, texts in `LICENSE-MIT` and `LICENSE-APACHE`).
