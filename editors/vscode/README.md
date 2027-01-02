# Jai for Visual Studio Code

> [!NOTE]
> This project is unofficial and is not affiliated with or endorsed by Thekla, Inc. or the official Jai project.

Language support for Jai from [Jacket](https://github.com/matteopolak/jacket), the toolchain behind `jaic`: the `jailsp` language server, `jailint` lints and fixes, `jaifmt` formatting and syntax highlighting.

![Hover over a struct: its fields, size and alignment](https://raw.githubusercontent.com/matteopolak/jacket/main/editors/vscode/images/hover.png)

## Features

- **Errors as you type** from the real compiler, with hover (types, values, memory layout), completion, go to definition, references, rename, inlay hints, signature help, code lenses, `#insert`/`#run`/macro expansions and *Add `#import`* fixes.

  The places an error's notes point to, such as the call that instantiated a procedure with the error, get a green wavy underline, and hovering one shows the whole error (`jacket.diagnostics.underlineRelated`; the colour is `jai.relatedDiagnostic`).

  ![A type mismatch reported inline](https://raw.githubusercontent.com/matteopolak/jacket/main/editors/vscode/images/error.png)

- **Completion** of members, procedures, modules and directives, with auto-import: `prin` offers `print` and adds `#import "Basic";` when accepted (likewise for your own modules, and `#load` for your project's other files; `jacket.completion.autoImport`). A `jacket.toml` at the project root can name its entry files and module folders (`[project]`).

  ![Completing the fields of a struct](https://raw.githubusercontent.com/matteopolak/jacket/main/editors/vscode/images/completion.png)

- **Inline assembly help**: inside `#asm` blocks, completion and hover for every instruction jaic accepts, with its operand forms and the CPU feature it needs, and signature help for its operands.

  ![Completing an AVX2 instruction in an #asm block](https://raw.githubusercontent.com/matteopolak/jacket/main/editors/vscode/images/asm-completion.png)

- **Refactorings** in the lightbulb menu: extract the selected expression into a variable, extract statements into a procedure (parameters and results worked out; declined when it cannot be done safely), inline a variable, add the missing cases of an `if x == {` on an enum, add the missing fields of a `Type.{...}` literal, and convert between `ifx` and `if`/`else`. None is offered where it would drop a comment. Rename is refused when the new name would change what some use refers to, or when the name is also written in an `#insert` string. **Call hierarchy** (incoming and outgoing calls) and **expand selection** work too.
- **Lints** from `jailint` with quick fixes; `source.fixAll.jailint` applies every safe fix, on demand or on save. Unsaved edits to `jacket.toml` apply at once.

  ![A jailint warning and its documentation link](https://raw.githubusercontent.com/matteopolak/jacket/main/editors/vscode/images/lint.png)

  ![The quick fix for it](https://raw.githubusercontent.com/matteopolak/jacket/main/editors/vscode/images/quick-fix.png)

- **Formatting** with `jaifmt`, honouring the `[format]` table of `jacket.toml` (including its `ignore` globs); works with `editor.formatOnSave`.

  ![A file before and after Format Document](https://raw.githubusercontent.com/matteopolak/jacket/main/editors/vscode/images/formatting.png)

- **Doc comments**: the comment above a declaration is shown as Markdown in hover, completion and signature help, with per-parameter docs (`- name: text` in the comment) and `[print]` / `[Type.field]` / `[text](print)` links you can click or go to the definition of. The Markdown in comments is highlighted, and fenced code in them as Jai.
- **Highlighting**: a TextMate grammar for keywords, directives, here-strings, numbers (`0x`, `0b`, `0h`, `_`), nested comments, declarations and `$T`/`$$x` polymorph variables, refined by the server's semantic tokens.
- **Embedded languages**: a here-string whose terminator names a language is highlighted as that language: `#string WGSL`, `GLSL`, `HLSL`, `SQL`, `JSON`, `HTML`, `CSS`, `JS`, `TS`, `PY`, `SH`, `C`, `CPP`, `RUST`, `YAML`, `TOML`, `JAI` and more (ignoring case). A WGSL grammar is bundled; GLSL and Metal need an extension that provides their grammar. Other terminators (`END`) stay plain strings.
- **Commands**: *Jacket: Run File* (`jacket run file.jai`: build natively, then run), *Build File* and *Check File* (`jaic file.jai [-check]`) in a terminal, *Restart Language Server*, *Download Toolchain*, *Move Settings to jacket.** (copies `jai.*` settings you set to their `jacket.*` names; the old names are deprecated but still work).
- **Status bar**: *jacket* is always visible on the left. It shows the memory the language server holds (`$(check) jacket • 858 MiB (15 MiB active)`; the bracket is how much is in RAM now, left out when it is within about 10%), the indexing progress while it indexes (`jacket • indexing 42% • 212 MiB`), a spinning icon while it checks and a slashed circle when the server is stopped. Hovering it summarises the programs, the state and the memory limit when there is one, with links to show the programs, check them again, change what is checked in the background, restart the server and show its output. Clicking it opens the list: open a program's entry file, check it again, or unload it (it is no longer checked in the background until you load it again; its open files still are). The list also checks every program again, changes what is checked in the background, restarts the server or shows its output. **Jacket: Show Programs** opens the same list.
- **Debugging** a program: F5 on Linux or macOS starts [`jacket debug`](../../docs/tools/debugging-programs.md), which builds the program and runs it under `lldb-dap` with breakpoints, conditions, logpoints and stepping. In a jacket project it debugs the project, or the open file if it has a `main` of its own, such as an example. A program on Windows is built with `jaic -O0` and debugged with [CodeLLDB](https://marketplace.visualstudio.com/items?itemName=vadimcn.vscode-lldb). A `jai` launch configuration (`{ "type": "jai", "request": "launch", "file": "${file}" }`) debugs one file; `args` and `cwd` are optional. Debugging tests is not available yet.
- **Debugging compile-time code**: a `jai-compile-time` launch configuration (`{ "type": "jai-compile-time", "request": "launch", "file": "${file}" }`, or `"via": "script"` for a build script) stops at breakpoints in `#run`, metaprograms and build scripts, and shows the call stack and variables. It needs no other extension; `"followWith"` can start a `jai` configuration after it. *Jacket: Debug Compile-Time Code* starts one for the open file.
- **`jacket.toml` completion, hover docs and validation** with [Even Better TOML](https://marketplace.visualstudio.com/items?itemName=tamasfe.even-better-toml) installed: this extension ships a schema for `jacket.toml`, and Even Better TOML picks them up automatically.
- Snippets, bracket and comment configuration, and a file icon.

## Getting the toolchain

The extension looks for `jailsp` in `jacket.server.path`, then on `PATH`, then next to `jacket.compiler.path` or the `jaic` on `PATH`. If none is found it **asks** before downloading the compiler release pinned into this extension (`jaic`, `jailsp`, `jailint`, `jaifmt`, `jacket` and the standard library) from [github.com/matteopolak/jacket/releases](https://github.com/matteopolak/jacket/releases), and checks it against SHA-256 checksums pinned into the extension. Set `jacket.toolchain.autoDownload` to `never` to turn this off, or `always` to skip the question. Prebuilt toolchains exist for macOS, Linux and Windows, each on x86-64 and arm64; elsewhere, build from source and set the paths.

## Settings

```jsonc
{
  "jacket.server.path": "",            // jailsp
  "jacket.compiler.path": "",          // jaic (Run/Build/Check)
  "jacket.formatter.path": "",         // jaifmt
  "jacket.stdlib.path": "",            // passed as JAIC_STDLIB
  "jacket.stdlib.prelude": "",         // JAIC_PRELUDE; relative to stdlib, or absolute
  "jacket.stdlib.readOnly": "auto",    // auto | always | never
  "jacket.toolchain.autoDownload": "prompt",
  "jacket.run.arguments": [],          // extra arguments for Run, Build, Check and debugging
  "jacket.completion.autoImport": true, // offer names from modules and files not imported yet
  "jacket.completion.callSnippets": "addParentheses", // or "fillArguments" / "none"
  "jacket.indexing": "",               // "all", "programs" (no tests) or "open"; empty asks once per project
  "jacket.comments.dimCode": true,     // dim the Jai code blocks inside comments
  "jacket.inlayHints.closingBraceMinLines": 25, // "// name" after a long procedure's "}"; 0 turns it off
  "[jai]": {
    "editor.formatOnSave": true,
    "editor.codeActionsOnSave": { "source.fixAll.jailint": "explicit" }
  }
}
```

See [the extension's documentation](https://github.com/matteopolak/jacket/blob/main/docs/editors/vscode-extension.md) for how it works and how to change it.

Standard library files open read-only, so a stray save does not change every program. With `auto` they stay editable when an open folder contains the standard library (working on the stdlib itself); `always` and `never` decide regardless. Run "Toggle Active Editor Read-only in Session" to edit one file anyway.

The prelude initializes built-in types and context before each program. `jacket.stdlib.prelude` overrides detection (`prelude/module.jai` by default); `~` expands to the home folder. Empty settings inherit `JAIC_PRELUDE`. See [prelude selection](../../crates/jaic-syntax/src/paths.rs).
