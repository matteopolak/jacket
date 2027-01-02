# Debug information

The programs jacket builds carry DWARF, or CodeView in a PDB for `-windows-msvc` targets, so lldb, gdb and the Visual Studio debuggers work on them. You can set breakpoints by `file.jai:line` or by procedure name, step, read a backtrace in Jai names, and print locals, parameters and globals with their Jai types. It is written at every optimization level.

A Windows program names its PDB without a folder. Debuggers, the crash report and `Debug` look for it beside the `.exe` or `.dll` it belongs to, so move the two together.

```sh
jaic main.jai -exe prog
lldb --batch -o 'b main.jai:19' -o run -o bt -o 'frame variable' ./prog
```

A procedure's result has its type, so a debugger prints what one returns (gdb `finish`). The debug formats give a procedure one result type, which is the first of several.

A debugger on its own shows a `string` as the struct it is, a count and a pointer. The [visualizers](debugger-visualizers.md) make it show the text, and do the same for arrays, `Any`, `Table` and the rest.

`-no_debug_info` turns debug information off, as does `options.emit_debug_info = .NONE` in a build program.

## Polymorphic procedures in cdb

A polymorphic procedure has one line of source and a function for each instance, so cdb answers a `file.jai:line` breakpoint in it with `Ambiguous symbol error`, as it does for a C++ template. Break by name instead: `bm prog!f*` sets a breakpoint in every instance of `f` (and in whatever else starts with `f`), and `x prog!f*` lists them with their names, `prog!f#1736353897 (int64)` and so on. For one instance, give `bm` the name with `?` in place of the `#`, which is a wildcard character in cdb's patterns: `bm prog!f?1736353897`.

## Editors

In VS Code a launch configuration of type `jai` debugs a jacket project with [`jacket debug`](../tools/debugging-programs.md), and a file outside a project with CodeLLDB; [the extension's page](../../editors/vscode/README.md) has its settings. Neovim uses `lldb-dap` through nvim-dap, configured as in [its page](../../editors/nvim/README.md#debugging).

## Where it ends up

On Linux the DWARF is in the executable. macOS linkers leave it in the object files: an unoptimized build keeps them in a `.build` folder beside the program, where lldb finds them (add `.build/` to `.gitignore`), and an optimized build collects it into a `.dSYM` bundle with `dsymutil`. Setting `JAIC_DSYM` writes the bundle at any level.

The DWARF is version 4 on Apple targets and 5 elsewhere, except that `direct` (unoptimized builds) writes 4 everywhere. The compile unit calls its language C99, so the expressions you give lldb are C expressions: the second element of an array view is `p xs.data[1]`.

## Unions

The members of an unnamed struct or union are members of the type that holds it, so `p shape.box.x` needs no name for the part in between.

lldb, gdb and cdb show every member of a tagged union, so read the one the tag names.

## `using`

A `using` member is an ordinary member under its own name, so lldb, gdb and cdb reach its members through it: `p player.body.position`, not `p player.position`. [`jacket debug`](../tools/debugging-programs.md) also finds such a member by its own name.

## `context`

A procedure that takes the hidden context has a variable named `context`, of type `Context`: `p context.depth`. It is the running context, so inside `push_context` it is the pushed one. A `#c_call` or `#no_context` procedure has none.

## Locals

A debugger shows a local from its declaration on. The parameters and locals of a macro are shown while you are in its code. In a program, the code of a macro from another file counts as part of the line that calls it, so stepping passes over it.
