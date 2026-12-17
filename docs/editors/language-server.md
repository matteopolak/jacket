# The language server, `jailsp`

`jailsp` is the Jai language server. Any editor that speaks the Language Server Protocol can use it, and the [VS Code](vscode-extension.md), [Neovim](neovim-plugin.md), [Emacs](emacs.md), [Zed](zed-extension.md) and [Helix](other-editors.md) pages show how to connect each one. The same server runs in the browser [playground](../tools/playground.md).

Start it with `jacket lsp` or by running `jailsp`; it talks to the editor over standard input and output.

## What it does

`jailsp` compiles the open project with `jaic`, so what it shows is what the compiler understood. While the text does not parse, the features that need only syntax keep working: syntax errors, highlighting, outline, folding and `#import` and `#load` links.

- **Diagnostics.** Compiler errors and warnings with their notes and suggested fixes, plus [`jailint`](../tools/jailint.md) findings. Unreachable code is faded.
- **Completion.** Names in scope and members of a value, ranked by how well their type fits. Accepting a name from a module you have not imported adds the `#import` for you. Call snippets and postfix snippets (`.if`, `.not`, `.ref`) work in clients that support snippets.
- **Hover and signature help.** Types, doc comments written in Markdown ([doc comments](../tools/doc-comments.md)), the scope a declaration lives in, and the parameter you are typing.
- **Navigation.** Go to definition, declaration and implementation, find references, and call and type hierarchies.
- **Rename.** Renames a declaration and every use of it in your project. It refuses declarations outside the project's files.
- **Inlay hints.** Inferred types of variables and constants, argument names, `#run` results, closing-brace names for long procedures, and the names and types of loop values.
- **Semantic highlighting.** Colors that depend on what a name refers to, including format strings in `print` calls.
- **Code actions.** Quick fixes from the compiler and from lint rules, *Add missing cases* and *Add missing fields* with tab stops, and `source.fixAll.jailint` to apply every safe fix at once.
- **Code lenses.** *Run test* and *Debug test* above `@test` procedures, and *Run* and *Debug* above a program's `main`.
- **Formatting.** Whole file, a range, or as you type, through [`jaifmt`](../tools/jaifmt.md) with the project's `[format]` settings.
- **Linked editing.** Edits a local variable, parameter or loop name together with its uses.
- **Expansions.** The `jai.showExpansion` command shows what an `#insert`, `#run` or macro produced.
- **`jacket.toml`.** Completion, hover and checks for the project file ([details](jacket-toml-in-the-editor.md)).

Code in an `#if OS == ...` branch that the current target skips is checked by compiling for the other targets.

## What it needs

- The project is the nearest folder above the open file with a [`jacket.toml`](../tools/jacket.md#jackettoml). Its `[project]` table names the entry file and extra module folders. Without `entry`, `jailsp` looks for `build.jai`, `first.jai`, `main.jai` or `src/main.jai`.
- In a folder with no `jacket.toml`, a `build.jai`, `first.jai` or `main.jai` in any subfolder is the entry of its own program, unless another entry loads it. `.git`, `target` and `node_modules` are not searched.
- Changes to `jacket.toml` take effect when you save, not while you type ([saved configuration](../maintainers/compiler/saved-configuration.md)).
- Compile-time code in your project runs under a step budget and a time limit, so a looping `#run` stops at its own line ([limits](../tools/compile-time-limits.md)). In an [untrusted workspace](workspace-trust.md) it does not run at all.

## Settings

The server reads these settings. Each editor page shows where to set them.

| Setting | Default | Meaning |
| --- | --- | --- |
| `completion.autoImport` | `true` | Add the `#import` when you accept a name from an unimported module. |
| `completion.callSnippets` | `addParentheses` | `addParentheses`, `fillArguments` or `none`. |
| `inlayHints.closingBraceMinLines` | `25` | Show the name after the closing brace of a procedure, struct or enum at least this long. `0` turns it off. |
| `tests.codeLens` | `true` | Run and debug lenses over tests. |
| `codeLens.run` | `true` | Run and debug lenses over `main`. |
| `formatter.path` | empty | The `jaifmt` to use. Empty looks next to the server, then on `PATH`. |
| `trusted` | `true` | `false` runs no compile-time code ([workspace trust](workspace-trust.md)). |
| `indexing` | asks | `programs` checks the project except its test programs, `all` checks every file and `open` checks only open files. Unset, the editor asks the first time you open a project and remembers the answer. |

Environment variables are in the [reference](../tools/environment.md).

## Updates

`jailsp` shows a notice in the editor when a newer release exists ([update notice](../tools/update-notice.md)).

## How it works

[The language server internals](../maintainers/compiler/language-server.md) describe sessions, caching and the protocol details.
