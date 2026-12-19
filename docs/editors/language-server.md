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
- **Code actions.** Quick fixes from the compiler and from lint rules, *Add missing cases* and *Add missing fields* with tab stops, and `source.fixAll.jailint` to apply every safe fix at once. The compiler offers a fix where one edit is clear:
  - a misspelled name, member, named argument, module or `#load` path, when one name is close;
  - a missing `#import`, `;` or closing `}`;
  - `and` or `or` for `&&` or `||`, `=` for `==` in a condition, and `x += 1` for `x++`;
  - a statement after `push_context` put in braces, `#place a;` as `#overlay(a)`, and the older spellings of `#library`, `.*` and `#type`;
  - a cast, or a value that does not fit its type.

  Lint rules with a fix include the unused ones: *Delete* or *Export* an unused private declaration, remove an unused variable, parameter, import, note or suppression. A fix that changes what the program means is offered but never preferred.
- **Code lenses.** *Run test* and *Debug test* above `@test` procedures in any file, beside the code they test or in `tests/`, and *Run* and *Debug* above a program's `main`.
- **Formatting.** Whole file, a range, or as you type, through [`jaifmt`](../tools/jaifmt.md) with the project's `[format]` settings.
- **Linked editing.** Edits a local variable, parameter or loop name together with its uses.
- **Expansions.** The `jai.showExpansion` command shows what an `#insert`, `#run` or macro produced. A lens above each `#insert` offers `jai.showExpansion` (*Show generated code*) and `jai.showExpansionBeside`, or says the compile has not made the text yet. The text of an `#insert` is the document as generated, at the address the compile-time debugger names it by.
- **`jacket.toml`.** Completion, hover and checks for the project file ([details](jacket-toml-in-the-editor.md)).

Code in an `#if OS == ...` branch that the current target skips is checked by compiling for the other targets.

## What it needs

- The project is the nearest folder above the open file with a [`jacket.toml`](../tools/jacket.md#jackettoml). Its `[project]` table names the entry file and extra module folders. Without `entry`, `jailsp` looks for `build.jai`, `first.jai`, `main.jai` or `src/main.jai`.
- In a folder with no `jacket.toml`, a `build.jai`, `first.jai` or `main.jai` in any subfolder is the entry of its own program, unless another entry loads it. `.git`, `target` and `node_modules` are not searched.
- A folder below the workspace whose `jacket.toml` has a `[project]` table is a program of its own, found when the workspace opens, not when one of its files does.
- A file in a module folder (one with a `module.jai`) belongs to the program that imports the module, by name or with `#import,dir`, so it sees what that program gives it. Of several programs that import it, the smallest answers. A module file no program imports is checked as its module alone, and any other file no program reaches is checked on its own, so both still know the builtin types.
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
| `compileTime.runInEditor` | `true` | In a trusted workspace, run compile-time code with the real environment, compile-time services and real processes. `false` runs it in a sandbox ([what compile-time code can do](#compile-time-code-in-the-editor)). |
| `indexing` | asks | `programs` checks the project except its test programs, `all` checks every file and `open` checks only open files. Unset, the editor asks the first time you open a project and remembers the answer. |

Environment variables are in the [reference](../tools/environment.md).

## Compile-time code in the editor

In a trusted workspace the server runs your `#run` code to show its value as an inlay hint after the `#run`, and to check the code that depends on it.

- **Clock.** Reading the time gives the real time (UTC). A `#run` that reads the clock keeps the value from its last evaluation. It runs again only when its body or something it reads changes, not as time passes. Its hover says when it was evaluated, and the build uses its own time.
- **Processes.** With `compileTime.runInEditor` on, `run_command` and `create_process` start the program for real, in the project's folder and with the server's environment, so a `#run` that runs `git rev-parse --short HEAD` shows the real revision. The value is a snapshot of that run, and the hover says what ran and when (`Ran git rev-parse --short HEAD at 14:03:22 UTC`). A program may run for five seconds and the code may read one mebibyte of its output; a program that goes over is killed and the hint shows `= (timed out)` or `= (too much output)` with no value. A program the code gives no pipe for its output has its output dropped. With the setting off, a `#run` that tries shows `= (needs the build: starts a process)` and no value, even when the code has a fallback for a failed process, because the fallback is not what the build computes. "Replace #run with its value" is not offered for a value a program produced.
- **Environment.** With `compileTime.runInEditor` on, `getenv` reads the real environment. Off, the sandbox hides it, and a `#run` that reads a variable shows `(needs the build: reads the environment)`. "Replace #run with its value" is not offered for a value that needed the build or read the clock.
- **Files.** Reads see your open buffers and the files on disk. Writes stay in memory and never reach the disk, and the editor produces no executables or objects.
- **Network.** Not available; the code fails at its place.
- **Exit.** `exit` in compile-time code ends that `#run` where it is called, as it ends the build, and is not an error: a build script that prints its usage and exits when it has no arguments shows no diagnostic. What it would have done after the call is not known to the editor. A note "while running compile-time code started here" marks the first line of the `#run`, not the whole block.
- **Edits.** Changing a `#run` block, or a procedure it calls, runs it again, as a fresh check would. A `#run` that started a program keeps its value across every other edit: a comment, or a declaration its code does not name directly or through the declarations it names, does not start the program again. Edits made in quick succession are one check, started when typing pauses.

An untrusted workspace runs none of this ([workspace trust](workspace-trust.md)).

## Indexing progress

During its background checks the server shows what it is doing, for example `checking 3,410/9,800 procedures`, `parsing 212/480 files` or `running #run build() (first.jai:18)`. A build metaprogram that creates workspaces shows as `compiling workspace 2 (name, from build)`. The percentage counts files read and procedures checked out of those found so far, so it can move in uneven steps. It never goes back, and it is left out when compile-time code runs, since nothing says how long that takes. Nothing shows for work that ends within half a second, and updates come at most ten times a second.

VS Code shows this in the status bar item and its tooltip. Editors that show work-done progress, such as Neovim, show it in their own progress area.

Indexing keeps the diagnostics of each program it checks and lets go of the compile once they are made, unless an open file belongs to that program. A project of many programs therefore holds about one program's compile while it is indexed, and a program is compiled again when one of its files is opened.

## Updates

`jailsp` shows a notice in the editor when a newer release exists ([update notice](../tools/update-notice.md)).

## How it works

[The language server internals](../maintainers/compiler/language-server.md) describe sessions, caching and the protocol details.
