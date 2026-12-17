# Editors

Editor support comes from one program, the [language server `jailsp`](language-server.md), plus a small plugin for each editor.

| Editor | What you get | Page |
| --- | --- | --- |
| VS Code | grammar, snippets, the language server, formatting, a test explorer, run, build and check commands, and a toolchain downloader | [VS Code](vscode-extension.md) |
| Neovim 0.11+ | the language server, formatting, a syntax file, a `:Jai` command and a toolchain downloader | [Neovim](neovim-plugin.md) |
| Emacs 29+ | `jai-mode` with highlighting and indentation, and the language server through Eglot | [Emacs](emacs.md) |
| Zed | the language server and a Tree-sitter grammar | [Zed](zed-extension.md) |
| Helix and others | the language server over standard LSP | [Helix and other editors](other-editors.md) |

Two pages apply to every editor:

- [Workspace trust](workspace-trust.md): in an untrusted folder, the language server never runs the project's compile-time code.
- [`jacket.toml` in the editor](jacket-toml-in-the-editor.md): completion, hover and checks for the project file.

The [playground](../tools/playground.md) runs the same language server in the browser.
