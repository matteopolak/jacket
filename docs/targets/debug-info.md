# Native debug information

`jaic` emits DWARF (CodeView for `-windows-msvc` triples), so lldb and gdb can debug compiled Jai: breakpoints by `file.jai:line` or procedure name, stepping, backtraces with Jai names, and locals, parameters and globals with Jai types. It is on by default at every optimisation level.

```
$ jacket build main.jai -exe prog
$ lldb --batch -o 'b helper.jai:23' -o run -o bt -o 'frame variable' ./prog
```

## Editors

To see strings, arrays, `Any`, enums, `Table` and `String_Builder` as Jai values, load the [debugger visualizers](debugger-visualizers.md) (`jacket debugger` prints how).

VS Code: with CodeLLDB installed, a launch configuration of type `jai` builds the file with `jaic -O0` and starts it under lldb (`file`, `program`, `args`, `cwd`; [the extension's README](../../editors/vscode/README.md)). Neovim: the nvim-dap configuration is in [its README](../../editors/nvim/README.md#debugging).

## Options and format details

- Off with `-no_debug_info` or `options.emit_debug_info = .NONE` in a metaprogram.
- The compile unit's file is named by its whole path. DWARF 5 (not Apple) keeps that file as line table entry 0 and LLVM folds every later file with the same name into it, so without a unique name the lines of every `module.jai` would read as the main file's and a coverage run would count none of them.
- A function's file is the one it is written in. Compiler-made functions name a file themselves (`FnCtx::new`); a `#modify` body is in the file of its block, not in the first file the compiler read.
- DWARF 4 on Apple, 5 elsewhere (Cranelift writes 4 everywhere). The compile unit language is C99, so lldb expressions use C syntax (`p xs.data[1]`).
- `JAIC_DSYM=1`.
