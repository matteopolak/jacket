# Editors

Nearly everything an editor knows about your Jai code comes from one program, the [language server `jailsp`](language-server.md), so what differs between editors is how much the plugin around it does for you.

| Editor | What the plugin or setup gives you | Page |
| --- | --- | --- |
| VS Code | grammar, snippets, the language server, formatting, a test explorer, run, build and check commands, and a toolchain downloader | [VS Code](vscode-extension.md) |
| Neovim 0.11+ | the language server, formatting, a syntax file, a `:Jai` command and a toolchain downloader | [Neovim](neovim-plugin.md) |
| Emacs 29+ | `jai-mode`, with highlighting and indentation, and the language server through Eglot | [Emacs](emacs.md) |
| Zed | the language server and a Tree-sitter grammar | [Zed](zed-extension.md) |
| Helix and others | the language server over standard LSP | [Helix and other editors](other-editors.md) |

Whichever you use, the server compiles the project you open, including the code it runs at compile time, so read [workspace trust](workspace-trust.md) before opening someone else's. It also checks and completes [`jacket.toml`](jacket-toml-in-the-editor.md) itself. If you only want to see what it does, the [playground](../tools/playground.md) runs the same server in the browser.
