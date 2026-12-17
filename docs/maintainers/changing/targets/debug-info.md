# Changing Native debug information

Notes for changing the code behind [Native debug information](../../../targets/debug-info.md).

## Making a change

- New named variable: `self.debug_var(f, scope, name, span, ty, addr, 0)` where the entity is added. The address must stay valid for its scope.
- New type kind: `describe_debug_type` (sema) and `DebugInfo::ty` (backend).
- Lines come only from statements in the procedure's own file; macro or `#insert` code from other files keeps the caller's line.
- Windows: `DebugFormat::for_triple` selects CodeView, and `link` passes `/DEBUG /PDB:<stem>.pdb`.
- Gotchas: every call to a function with debug info inside a function with a `DISubprogram` needs a location, so never build calls while the builder has none. Allocas get no location. Use the helpers in `crates/jaic-llvm/src/llvm_c/debuginfo.rs` (the only place that calls the DIBuilder), not inkwell's `insert_declare_*`. On ELF, tail-merged `.debug_str` makes `llvm-dwarfdump --verify` complain; the tests tolerate exactly that.

## How debug information is produced

1. **Sema records** (`sema/debug_info.rs`), only when `Options::debug_info` is set (never for `-interp`/`-check`):
   - `begin_func_debug` gives each procedure an `ir::FuncDebug` table: name, line, lexical scopes, variables.
   - `debug_var` records a named local, parameter, result or loop variable with its type, line and the IR value holding its address. Temporaries and `_` are skipped.
   - Every `Inst::Loc` carries a scope index so the backend picks the right lexical block. A macro expansion's block nests in the block of its call site, so a breakpoint in the body shows the caller's locals as well as the body's own.
   - `collect_debug_types` turns each referenced type into an `ir::DebugType`. `string` is `{count, data}`, arrays are `{count, data, allocated, allocator}`, `Type` is a typedef of `*Type_Info`, and `Code` and procedure types are typedefs of `*void`. An `enum_flags`'s underlying type is a typedef named `enum_flags <base>`, CodeView names are natvis-compatible templates (`jai::Array_View<s64>`), and a struct declared in another's body (`StructInfo::owner`) is nested in its owner (`DebugType::scope`), so debuggers name it `Table(...)::Entry`.; the [debugger visualizers](../../../targets/debugger-visualizers.md) read both.

2. **LLVM backend** (`jaic-llvm/src/debuginfo.rs`, hooks in `lower.rs`):
   - One DIBuilder and compile unit per module; each split codegen unit has its own. Each function gets a `DISubprogram`.
   - Code before the first statement (parameter spills, stack-trace bookkeeping) is line 0, which debuggers skip. The entry branch carries the first statement's line, so `b proc` stops with parameters readable.
   - A variable at a `SlotAddr` gets a `#dbg_declare` on that alloca. Aggregate parameters arrive by pointer, so the pointer is stored in a `dbg.addr` slot with `DW_OP_deref`.
   - A lexical block is made only for a scope that declares a variable; locations in any other scope use the nearest enclosing one that does, so the variables visible at each location are the same and the compiler builds fewer scopes (`stand_in_scopes`).
   - Scalars are typedefs over DWARF base types, because LLDB names base types after the C type of the same size (`s64` would print as `long`).

3. **Cranelift backend** (`jaic-cranelift/src/debuginfo.rs`) writes the same description: DWARF with `gimli` through `jaic-dwarf` (shared with the TPDE backend, which writes line tables and procedures only: [TPDE backend](../../native/tpde-backend.md)), and on Windows CodeView (`codeview.rs`) with the natvis-compatible names of `jaic-native/src/codeview_names.rs`; lines come from Cranelift's source-location ranges, variables are at frame-pointer offsets. See [Cranelift backend](../../native/cranelift-backend.md).

4. **CLI, macOS.** The linker leaves DWARF in the object files. An optimised build (`-O1`+) runs `dsymutil` into `output.dSYM`. An `-O0` build skips that and keeps its objects in `.build/` beside the output (or in `-intermediate_path`, which `jacket build` sets to the [output folder](../../../tools/output-folder.md)), which lldb reads through the debug map; add `.build/` to `.gitignore`. A sanitized build writes the `.dSYM` at `-O0` too. A build that will run `dsymutil` looks for it before compiling and stops with an error if it is missing (see [prerequisites](../../../tools/prerequisites.md)). `JAIC_DSYM=1` writes the `.dSYM` and deletes objects at any level. On Linux the linker copies `.debug_*` into the executable.

## Tests and related pages

LLVM's DIBuilder; `dsymutil` on macOS. Tests: `crates/jaic-cli/tests/debug_info.rs` builds `tests/compiler/native/debug-info/` with each backend, checks `llvm-dwarfdump --verify` and drives `lldb --batch --no-lldbinit`; each test skips when its tool is missing. Related: [LLVM backend](../../native/llvm-backend.md), [IR](../../compiler/ir.md), [stack traces](../../../tools/stack-traces.md).
