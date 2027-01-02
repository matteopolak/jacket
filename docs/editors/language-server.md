# The language server, `jailsp`

`jailsp` is the Jai language server, and any editor that speaks the Language Server Protocol can use it. There are pages for [VS Code](vscode-extension.md), [Neovim](neovim-plugin.md), [Emacs](emacs.md), [Zed](zed-extension.md) and [Helix and others](other-editors.md), and the [playground](../tools/playground.md) runs the same server in a browser. Start it with `jailsp` or `jacket lsp`, and it talks over standard input and output.

It compiles your project with `jaic`, so what it shows you is what the compiler understood. While the text doesn't parse, whatever needs only the syntax carries on: syntax errors, highlighting, the outline, folding and links on `#import` and `#load`.

## Feature list

Diagnostics are the compiler's errors and warnings, with their notes and suggested fixes, together with the findings of [`jailint`](../tools/jailint.md). Unreachable code is faded. An `#if OS == ...` branch that your target skips is checked too, by compiling for the other targets.

Completion offers the names in scope and the members of a value, ranked by how well their type fits where you are. It also offers names from modules you haven't imported and adds the `#import` when you accept one, and in clients with snippet support there are call snippets and postfix ones such as `.if`, `.not` and `.ref`. Hover and signature help show types, [doc comments](../tools/doc-comments.md) written in Markdown, the scope a declaration lives in and which parameter you're typing.

For getting around there's go to definition, declaration and implementation, find references, highlighting of the other uses of the name under the cursor, workspace symbol search, expanding a selection to the enclosing syntax, clickable `#import` and `#load` paths, and call and type hierarchies. Rename changes a declaration and every use of it in your project, and refuses anything declared outside the project's files. Linked editing changes a local, a parameter or a loop name along with its uses.

Inside `#asm` blocks, completion, hover and signature help cover instructions, operands and registers.

Inlay hints show inferred types, argument names, the results of `#run`, the names and types of loop values and, after the closing brace of a long procedure, its name. Semantic highlighting colours a name by what it refers to, format strings in `print` calls included.

Code actions include the fixes from the compiler and the lint rules, *Add missing cases* and *Add missing fields* with tab stops, and `source.fixAll.jailint` to apply every safe fix at once. The compiler offers a fix when a single edit is clearly right: a misspelled name, member, named argument or module path with one close match, a missing `#import`, `;` or `}`, `and` or `or` for `&&` or `||`, `=` for `==` in a condition, `x++` for `x += 1`, braces for the statement after a `push_context`, `#place a;` rewritten as `#overlay(a)`, a misspelled `#load` path, the older spellings of `#library`, `.*` and `#type`, or `,trunc` or `,force` on a cast. A lint fix can delete or export an unused private declaration and remove an unused variable, parameter, import, note or suppression. A fix that would change what the program means is offered but never marked as preferred.

Above a `@test` procedure there are *Run test* and *Debug test* lenses, and above a program's `main`, *Run* and *Debug*. VS Code cannot debug a single test yet, so there *Debug test* only says so. Above each `#insert` is a lens that shows the code it generated (`jai.showExpansion`, or `jai.showExpansionBeside` to open it alongside), and the same command shows what a `#run` or a macro produced. A polymorphic procedure has a lens listing the versions your program made of it (`jai.showPolymorphs`), and an expensive compile-time evaluation one with its steps and time, which `jai.showCompileTimeCosts` lists for the whole project ([costs](../tools/compile-time-limits.md#finding-slow-compile-time-code)). Formatting a file, a range or as you type goes through [`jaifmt`](../tools/jaifmt.md) with the project's `[format]` settings. In `jacket.toml` there are [checks, completion and hover](jacket-toml-in-the-editor.md).

## Finding your project

The project is the nearest folder above the open file with a [`jacket.toml`](../tools/jacket.md#jackettoml), whose `[project]` table names the entry file and any extra module folders. Without an `entry`, the server looks for `build.jai`, `first.jai`, `main.jai` or `src/main.jai`. In a folder with no `jacket.toml` at all, every `build.jai`, `first.jai` or `main.jai` in a subfolder is the entry of its own program unless another entry loads it (`.git`, `target` and `node_modules` aren't searched). In any workspace, a subfolder whose own `jacket.toml` has a `[project]` table is a separate program, found as soon as the workspace opens.

A file in a module folder, one with a `module.jai`, is checked as part of a program that imports it, so it sees what that program gives it, and when several do, the smallest one answers. A module no program imports is checked by itself, as is any other file that no program reaches, and both still know the built-in types. Edits to `jacket.toml` take effect when you save.

Your project's compile-time code runs under a step budget, and an optional time limit, so a `#run` that loops forever stops with an error on its own line ([limits](../tools/compile-time-limits.md)). In an [untrusted workspace](workspace-trust.md) it doesn't run at all.

## Settings

Each editor's page says where to set these.

| Setting | Default | What it sets |
| --- | --- | --- |
| `completion.autoImport` | `true` | whether accepting an unimported name adds its `#import` |
| `completion.callSnippets` | `addParentheses` | what accepting a procedure inserts: `addParentheses`, `fillArguments` or `none` |
| `inlayHints.closingBraceMinLines` | `25` | how long a procedure, struct or enum must be for its name to follow the closing brace (`0` for never) |
| `tests.codeLens` | `true` | whether tests get run and debug lenses |
| `codeLens.run` | `true` | whether `main` gets them |
| `formatter.path` | empty | the `jaifmt` to use; empty means the one beside the server, then the one on `PATH` |
| `trusted` | `true` | whether compile-time code runs ([workspace trust](workspace-trust.md)) |
| `compileTime.runInEditor` | `true` | whether it gets the real environment, services and processes in a trusted workspace ([below](#compile-time-code-in-the-editor)) |
| `indexing` | asks | what is checked in the background: `programs` (the project without its test programs), `all` or `open` (only open files); unset, you're asked the first time and the answer is remembered |

The environment variables are listed in the [reference](../tools/environment.md).

## Compile-time code in the editor

In a trusted workspace the server runs your `#run` code, both to check what depends on it and to show its value as a hint after the `#run`. It isn't the same as a build, and the differences are worth knowing. When that code fails, a note "while running compile-time code started here" marks the first line of the `#run`.

The clock reads the real time, in UTC. A `#run` that read it keeps the value it got, since it only runs again when its body or something it reads changes, and hovering it says when that was. The build reads its own clock.

With `compileTime.runInEditor` on, `run_command` and `create_process` really start the program, in the project's folder and with the server's environment, so a `#run` that runs `git rev-parse --short HEAD` shows your actual revision, and the hover says what ran and when. A program gets five seconds, and the code may read one mebibyte of its output; past either it is killed and the hint reads `= (timed out)` or `= (too much output)`. Output the code gives no pipe for is dropped. `getenv` reads the real environment too.

With the setting off, there is no environment and no processes, and a `#run` that wants them shows `(needs the build: starts a process)` or `(needs the build: reads the environment)` with no value, even if your code has a fallback for the failure, because the fallback isn't what the build would compute. *Replace #run with its value* is withheld for a value that needed the build, read the clock or came from a program.

Your compile-time code reads your open buffers and the files on disk, while what it writes itself stays in memory, and the editor produces no executable. The code has no network of its own. A program it starts with `compileTime.runInEditor` on is a real one, though, run with your permissions, so it can change your files and use the network like any other command. `exit` ends the `#run` that calls it without being an error, so a build script that prints its usage and exits when it gets no arguments shows no diagnostic, though the editor can't know what the script would have done next.

A polymorph or macro that nothing uses is checked with made-up values for its parameters. Compile-time code in it that names a parameter, a local variable or a constant made from one doesn't run, since no build would give it that value. The rest of its compile-time code runs without `compileTime.runInEditor`: it starts no program or service and reads no environment, since no build runs it until something uses the macro or polymorph.

Editing a `#run` block, or a declaration it uses, directly or through others, runs it again. One that started a program keeps its value through edits to anything else, so a comment somewhere else doesn't start the program again. Edits made in quick succession are checked once, when you pause.

## Progress and updates

While it works in the background the server reports what it's doing, such as `checking 3,410/9,800 procedures`, `parsing 212/480 files` or `running #run build() (first.jai:18)`. VS Code shows this in its status bar and Neovim in its progress area. The percentage counts what has been read and checked out of what has been found so far, so it can advance unevenly, but it never goes back, and it's left out while compile-time code runs.

Indexing keeps each program's diagnostics and drops the compile that produced them unless one of your open files belongs to it, so a project with many programs holds about one compile at a time, and opening a file compiles its program again. When a newer release exists the server says so ([update notice](../tools/update-notice.md)).
