# Low-level IR

`crates/jaic/src/ir.rs` defines the one IR that `sema/lower.rs` produces and both the interpreter (`interp/`) and the LLVM backend (`crates/jaic-llvm`) consume. A whole compilation is one `ir::Program`.

## Structure of the IR

- Scalars live in virtual registers, each defined once (`I8 I16 I32 I64 F32 F64 Ptr`; bools are `I8`). Aggregates always live in memory. Locals are stack `Slot`s, so there are no phi nodes; LLVM's mem2reg recovers SSA.
- A `Func` is `Block`s of `Inst`s, each ending in one `Term` (`Jump`, `Branch`, `Switch`, `Ret`, `Unreachable`).
- `Conv::Jai` passes an optional context pointer, then parameters (aggregates by pointer to the caller's value), then one out-pointer per aggregate result. `Conv::C` is the platform ABI ([C ABI](../native/c-abi.md)).
- The callee reads an aggregate parameter in place. `Builder::param_copy` emits an entry copy anyway and `finish` drops it unless the body took `*p` of the whole parameter (`note_address_taken`), so a pointer to a member (`p.bytes.data`) points into the caller's variable, as in the reference. `#compile_time` procedures, which may assign to parameters, always copy.
- `Program` holds lazily lowered functions, globals (bytes plus relocations), foreigns, the globals reset before `main`, the stack-trace layout and [debug info](../../targets/debug-info.md) tables.
- A constant that needs an address while lowering (an argument passed by pointer, a cast to `Any`) is copied to a stack slot by `Compiler::spill_temporary`. When a body is lowered, `ir::escaping_temporary` follows those copies' addresses through offsets, integer casts and arithmetic, and through stack memory. If one is returned, written to result memory or stored in a global, the compile fails with an internal compiler error at the constant. Such a pointer has to point at the constant's lasting storage (`Compiler::storage_address`) instead.
- `Func::trusted` lists values never null (context pointer, stack-trace addresses, incoming aggregate parameters) so native code skips null checks and marks such parameters `nonnull`. `Inst::PtrAdd { inbounds }` is set only by the builder's allocation proof ([LLVM backend](../native/llvm-backend.md)). `Func::inline` becomes `alwaysinline` / `noinline`.

## Changing the IR

- New instruction or intrinsic: add the variant in `ir.rs`, emit it from sema, implement it in `interp/` and `crates/jaic-llvm/src/lower.rs`. A backend missing a variant fails to compile.
- Keep `Inst` small (24 bytes, asserted); function bodies are a large share of compiler memory. Box big operands.
- Keep aggregates in memory; aggregate-valued registers would break both backends and the C ABI.
- `jaic file.jai -emit_ir out.ll` writes the LLVM IR, the quickest way to inspect lowering.

## Temporaries a branch reads

A macro fills the slots of its parameters (a default message, the caller's location, the argument list of `assert(ok, "bad %", x)`) before its body runs, and only the failing side of `if !ok` looks at them. `ir::sink_initializers` moves the stores, copies and fills of such a slot to the start of that side, and drops the ones nothing reads, in the procedures that call a `@Cold` one (`assert_helper`): the analysis costs more than a build saves anywhere else. `prepare_compiled_output` runs it before a native backend sees the program, and the interpreter plans the same moves when it builds ops (`ir::plan_sink`).

A slot moves only when every use of its address is a write, a read in the successor, a copy into another moving slot, or the address stored into another moving slot (an argument list pointing at its elements), and each value stored into it has one definition. Slots a debugger shows as variables never move. `-dev_no_sink` turns the pass off.
