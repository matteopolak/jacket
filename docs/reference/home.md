# Jacket

A compiler, standard library, language server, formatter and linter for the Jai programming language. Programs build for macOS, Linux, Windows, WebAssembly, Android, iOS and bare-metal boards. Jacket is unofficial and is not affiliated with or endorsed by Thekla, Inc. or the official Jai project.

## Install

On macOS and Linux:

```sh
brew install matteopolak/tap/jacket
```

Without Homebrew, `curl -fsSL https://jacket.matteopolak.com/install.sh | sh`. On Windows, in PowerShell:

```sh
irm https://jacket.matteopolak.com/install.ps1 | iex
```

Or with Scoop: `scoop bucket add jacket https://github.com/matteopolak/scoop-bucket`, then `scoop install jacket/jacket`.

`jacket upgrade` updates it, or `scoop update jacket` an install from Scoop. Editors: the [VS Code extension](../editors/vscode-extension.md), [jacket.nvim](../../editors/nvim/README.md) for Neovim, or `jailsp` as a language server anywhere else.

## Hello, world

```jai
#import "Basic";

main :: () {
    print("Hello, world!\n");
}
```

```sh
jacket run hello.jai
```

`jacket new app` starts a project with a `jacket.toml`; then `jacket run`, `jacket test`, `jacket fmt` and `jacket lint` work from anywhere inside it.

## Where to start

- [Basic](../../stdlib/Basic): printing, formatting, arrays, strings and allocation. Nearly every program imports it.
- [String](../../stdlib/String) and [Hash_Table](../../stdlib/Hash_Table) for text and lookups; [File](../../stdlib/File) and [File_Utilities](../../stdlib/File_Utilities) for the file system; [Process](../../stdlib/Process) and [Thread](../../stdlib/Thread) for running work.
- Extensions add what the standard library lacks: [Json](../../stdlib/Extensions/Json), [Http](../../stdlib/Extensions/Http), [Postgres](../../stdlib/Extensions/Postgres), [Args](../../stdlib/Extensions/Args), [Regex](../../stdlib/Extensions/Regex), [UI](../../stdlib/Extensions/UI) and [Testing](../../stdlib/Extensions/Testing). They are marked with a badge.
- [C and C++ libraries](../tools/c-libraries.md): over 50 of them, such as SDL3, raylib, Box2D and SQLite, added to a project with `jacket dep add`.

Every module is in the sidebar. Press <kbd>/</kbd> to search by name, or by signature: `string -> int` finds procedures that take a string and return an int.

## Learn

[The book](../book/README.md) teaches the language from the first program, then the tools: [testing](../book/testing.md), [benchmarking](../book/benchmarking.md), [documenting a library](../book/documenting.md), [dependencies](../book/dependencies.md), [the context and allocators](../book/memory.md), [memory safety](../book/memory-safety.md) and [other targets](../book/other-targets.md).

## Reference

- [Tools](tools.md), [lint rules](lint-rules.md) and [format rules](../tools/jaifmt-rules.md) list every command, check and setting.
