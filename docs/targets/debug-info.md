# Debug information

The programs jacket builds carry DWARF, or CodeView in a PDB for `-windows-msvc` targets, so lldb, gdb and the Visual Studio debuggers work on them. You can set breakpoints by `file.jai:line` or by procedure name, step, read a backtrace in Jai names, and print locals, parameters and globals with their Jai types. It is written at every optimization level.

```sh
jaic main.jai -exe prog
lldb --batch -o 'b main.jai:19' -o run -o bt -o 'frame variable' ./prog
```

A debugger on its own shows a `string` as the struct it is, a count and a pointer. The [visualizers](debugger-visualizers.md) make it show the text, and do the same for arrays, `Any`, `Table` and the rest.

`-no_debug_info` turns debug information off, as does `options.emit_debug_info = .NONE` in a build program.

## Editors

In VS Code, with CodeLLDB installed, a launch configuration of type `jai` builds the file and runs it under lldb; [the extension's page](../../editors/vscode/README.md) has its settings. Neovim uses `lldb-dap` through nvim-dap, configured as in [its page](../../editors/nvim/README.md#debugging).

## Where it ends up

On Linux the DWARF is in the executable. macOS linkers leave it in the object files: an unoptimized build keeps them in a `.build` folder beside the program, where lldb finds them (add `.build/` to `.gitignore`), and an optimized build collects it into a `.dSYM` bundle with `dsymutil`. Setting `JAIC_DSYM` writes the bundle at any level.

The DWARF is version 4 on Apple targets and 5 elsewhere, except that the Cranelift backend writes 4 everywhere. The compile unit calls its language C99, so the expressions you give lldb are C expressions: the second element of an array view is `p xs.data[1]`.
