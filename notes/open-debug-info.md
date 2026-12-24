# Open debug information items

## On this branch

- On `next`: every procedure has its result type.
- Not on `next`: union tags and `using` marks in the descriptions; the `context` variable; a shadowed variable kept until the new one is declared; a macro's value parameters (none for `#no_debug`).

## Left

- Positions in other files' macros and `#insert` text (`notes/debug-info-wip/positions.patch`, against e5a0f7e7): a build from a cache names a different `__jaic_file_N` than a fresh one (`examples/seek`), and a failed check's location changes with debug information.
- A variable from another file's macro or `#insert` text has the procedure's `decl_file`: `DebugVar` has no file.
- A frame per macro call (DWARF inlined subroutines, CodeView inline sites) is not written.
- Unique linkage names in `direct` are not written.
- Generated text and its address are not written.
- A lexical block per declaration grows `direct` debug sections by about 20%; open one only for a shadowing name (`notes/debug-info-wip/shrink-blocks.patch`, on top of the positions patch, never built).
- LLVM -O0: `break plain` stops before the parameters are stored, so `n` reads 0.
- `direct`: a failed bounds check's frame shows the procedure's last line, not the check's (check stubs have no line or scope).
- `direct`: no `DW_AT_prototyped`, so gdb passes `float32` arguments as doubles (`p fl(1.5, 2.5)` is 0).
- `direct`: no `DW_AT_alignment` for `#align`.
- `direct` describes the `__entry_point` shim; LLVM does not.
- `direct`: compiler-generated code takes the line before it where LLVM writes line 0.
- LLVM -O2: a global reads `<optimized out>` from some procedures.
- LLVM -O2: by-pointer aggregate parameters read `<optimized out>` at some breakpoints (seen once, not reproduced).
- A macro's value parameters are kept on every path, `-O2` included, unless the macro is `#no_debug`.
- Digest SHA through the CPU's SHA instructions (`notes/wip/digest-sha-hardware.patch`, against 525cd13a): waits for a decision, not tested against this base.
