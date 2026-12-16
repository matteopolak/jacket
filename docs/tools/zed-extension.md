# Zed

[jacket-zed](https://github.com/matteopolak/jacket-zed) is the Zed extension for Jai. It registers the Jai language for `.jai` files, highlights them with its Tree-sitter grammar, and starts the [`jailsp`](../compiler/language-server.md) language server.

## Install

The extension is not in Zed's extension list yet. Install it as a dev extension.

1. Install Rust with `rustup` (Zed builds the extension itself), and make sure `jailsp` is on your `PATH` (a [normal install](releases.md) does this).
2. Clone the extension: `git clone https://github.com/matteopolak/jacket-zed`.
3. In Zed, run `zed: install dev extension` and pick that folder.

## Settings

`jailsp` is found on `PATH`. If it isn't there, Zed shows an error that says how to install it or set the path. Zed's `settings.json`:

```json
{
  "lsp": {
    "jailsp": {
      "binary": { "path": "/path/to/jailsp", "arguments": ["--stdio"] },
      "initialization_options": { "trusted": true }
    }
  }
}
```

`initialization_options` is laid over the same defaults the [VS Code extension](vscode-extension.md) sends: completion, inlay hints, tests, code lenses, formatter and compile-time limits. `trusted` is `false` unless you set it, so `jailsp` runs no compile-time code until you do ([workspace trust](workspace-trust.md)).

## What you get

Highlighting, brackets, indentation, an outline of procedures and types, text objects (`vif`, `vac`, ...) and here-string language injection, plus everything `jailsp` offers: diagnostics, hover, completion, go to definition, rename, code actions, inlay hints and formatting.

The grammar, its tests and the extension's own checks live in the jacket-zed repository.
