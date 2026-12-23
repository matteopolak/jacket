# Zed

[jacket-zed](https://github.com/matteopolak/jacket-zed) is the Zed extension for Jai. It registers `.jai` files, highlights them with its own Tree-sitter grammar and starts [`jailsp`](language-server.md).

## Install

The extension isn't in Zed's extension list yet, so it goes in as a dev extension. Zed compiles it on your machine, which needs Rust from `rustup`, and `jailsp` has to be on your `PATH`, as it is after a [normal install](../tools/install.md). Clone the repository:

```sh
git clone https://github.com/matteopolak/jacket-zed
```

Then run `zed: install dev extension` in Zed and pick the folder you cloned.

## Settings

If `jailsp` isn't on `PATH`, Zed shows an error saying how to install it or where to name it, which is in `settings.json`:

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

`initialization_options` is laid over the defaults that the [VS Code extension](vscode-extension.md) sends for completion, inlay hints, tests, code lenses, the formatter and the compile-time limits, with one difference that matters: `trusted` is `false` here unless you set it. Until then `jailsp` runs none of the project's compile-time code ([workspace trust](workspace-trust.md)), and results that depend on a `#run` stay unknown.

Besides highlighting, the grammar gives you bracket matching, indentation, an outline of procedures and types, text objects (`vif`, `vac` and so on) and highlighting inside here-strings. The rest comes from the server: diagnostics, hover, completion, go to definition, rename, code actions, inlay hints and formatting. The grammar and the extension's tests live in the jacket-zed repository.
