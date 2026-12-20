# Workspace trust

`jailsp` has an untrusted mode, so opening a folder you don't trust never runs its code. Jai runs code at compile time (`#run`, build metaprograms, computed `#insert`, `#modify`), and the language server compiles the open project. In untrusted mode it never starts compile-time execution; trusted mode is the default.

## Setting it in your editor

| Client | Starts untrusted | Switches later |
| --- | --- | --- |
| any | `jailsp --untrusted`, or `initializationOptions: {"trusted": false}` | notification `jai/setTrusted` with `{"trusted": true}`, or `workspace/didChangeConfiguration` with `settings.jai.trusted` |
| VS Code | automatic: `trusted: vscode.workspace.isTrusted` | `onDidGrantWorkspaceTrust` restarts the client |
| Neovim | `trusted = false` in `setup()` or `vim.g.jai` | `require('jai').setup({ trusted = true })` |

`--untrusted` is a floor: `initializationOptions.trusted = true` can't lift it.

**VS Code.** In an untrusted workspace:

- The settings that name a program or what it runs are ignored when the workspace sets them: `jacket.server.path`, `jacket.compiler.path`, `jacket.formatter.path`, `jacket.stdlib.path`, `jacket.toolchain.autoDownload` and `jacket.run.arguments`.
- Run, Build and Check File refuse.
- The test explorer does nothing.
- `autoDownload: always` acts as `prompt`.
- Formatting keeps working.

**Neovim.** `trusted` also makes `:Jai run`, `build` and `check` refuse.

## What untrusted mode does

In untrusted mode the server refuses every compile-time execution of the workspace's own code. It treats the result of a refused `#run` as unknown, not as an error.

The standard library that ships with `jacket` is not the workspace's code: its `#run`s, such as the alignment of a `Vec`, still run, so its types keep their layout. Library code that reaches a procedure of the workspace, such as a callback it was given, is refused like any other.

Still works as before:

- parsing
- type checking that doesn't depend on compile-time results
- hover, go to definition and references
- completion
- formatting
- lints
- constant folding that doesn't need the interpreter (`#if` on literals, `size_of`)

What changes:

- A `#run` result is unknown, never an error.
- A file with a refused `#run` and an `#insert` gets no "unknown identifier" errors, since the inserted code could declare any name.
- A statement that needed a refused value keeps its names declared with a stand-in type, so later statements don't cascade. Hover on such a name shows `?`.
- A file that a build metaprogram compiles is normally checked through the program the metaprogram builds. Untrusted, it is compiled as its own root instead, so names only the metaprogram defines are reported unknown.

Switching modes clears the compile cache and republishes diagnostics, so open files re-analyse at once.

**Trusted mode still has a budget.** Trusted compile-time code runs in the editor's `SandboxHost` with a block budget per analysis and no real file access. Trust removes the refusal, not the sandbox. It adds read-only `getenv`, the real clock, programs started with `run_command` (five seconds and one mebibyte of output each), and lets [compile-time services](../extensions/service.md) answer from separate `jaic -interp` workers. The `compileTime.runInEditor` setting (`jacket.compileTime.runInEditor` in VS Code) turns the environment, services and processes off: a `#run` that needs them then shows `(needs the build)` instead of a value. [What compile-time code can do in the editor](language-server.md#compile-time-code-in-the-editor) lists each effect.
