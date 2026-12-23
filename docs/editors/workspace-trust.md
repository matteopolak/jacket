# Workspace trust

Jai runs code at compile time (`#run`, build metaprograms, computed `#insert`, `#modify`), and a language server has to compile your project to say anything useful about it, so opening a folder would run whatever its author put there. `jailsp` has an untrusted mode for folders you don't want that from, in which it never starts compile-time execution. Trusted is the default.

## Setting it in your editor

| Client | To start untrusted | To switch later |
| --- | --- | --- |
| any | `jailsp --untrusted`, or `initializationOptions: {"trusted": false}` | notification `jai/setTrusted` with `{"trusted": true}`, or `workspace/didChangeConfiguration` with `settings.jai.trusted` |
| VS Code | automatic: `trusted: vscode.workspace.isTrusted` | `onDidGrantWorkspaceTrust` restarts the client |
| Neovim | `trusted = false` in `setup()` or `vim.g.jai` | `require('jai').setup({ trusted = true })` |

`--untrusted` is a floor: with it, `initializationOptions.trusted = true` can't lift the restriction.

VS Code does more in an untrusted workspace than pass the flag on. Settings that name a program or what it runs are ignored when the workspace is what sets them (`jacket.server.path`, `jacket.compiler.path`, `jacket.formatter.path`, `jacket.stdlib.path`, `jacket.toolchain.autoDownload`, `jacket.run.arguments` and the like), Run, Build and Check File refuse, the test explorer does nothing and `autoDownload: always` behaves as `prompt`. Formatting keeps working. In Neovim, `trusted = false` also makes `:Jai run`, `build` and `check` refuse.

## What untrusted mode does

The server refuses every compile-time execution of the workspace's own code, and treats the result of a refused `#run` as unknown rather than as an error. The standard library that ships with `jacket` isn't the workspace's code, so its `#run`s, such as the one that works out the alignment of a `Vec`, still happen and its types keep their layout. Library code that reaches into the workspace, by calling a callback you gave it, is refused like any other.

Everything that doesn't depend on compile-time results works as before: parsing, type checking, hover, go to definition, references, completion, formatting, lints, and constant folding that needs no interpreter, such as `#if` on literals and `size_of`.

Where something does depend on a result, the server stays quiet rather than guessing. A file with a refused `#run` and an `#insert` gets no "unknown identifier" errors, since the inserted code could have declared any name. A statement that needed a refused value still declares its names, with a stand-in type, so that the lines after it don't fail in turn, and hovering such a name shows `?`. One case does produce errors: a file that a build metaprogram compiles is normally checked as part of the program the metaprogram builds, and untrusted it is compiled on its own, so names that only the metaprogram defines are reported unknown.

Switching mode clears the compile cache and checks the open files again at once.

## Trusted code is still sandboxed

Trust lifts the refusal. Compile-time code itself still runs in a sandbox, under a step budget, and what it writes stays in memory. Trust also gives it read-only `getenv`, the real clock, programs started with `run_command` (five seconds and one mebibyte of output each) and answers from [compile-time services](../extensions/service.md), which run in separate `jaic -interp` workers.

Those programs and workers are real processes with your permissions, outside the sandbox, so they can change your files and use the network. Turning `compileTime.runInEditor` off (`jacket.compileTime.runInEditor` in VS Code) takes away the environment, services and processes again, and a `#run` that needs them shows `(needs the build)` instead of a value. [Compile-time code in the editor](language-server.md#compile-time-code-in-the-editor) goes through each of these.
