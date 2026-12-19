# Our own code generator (`-backend direct`)

Status: Phase 0 is landed (interfaces, harness and a vertical slice on x86-64 Linux through the text emitters; see [direct-backend.md](direct-backend.md)). Phases 1 and 2 are not started.

A code generator written here, from the ISA manuals and the public ABI and object-format documents, for unoptimized builds first. It reads `ir::Program` and writes machine code in one pass per function, with no second IR. It is built in three phases: one session lands the interfaces (Phase 0), many sessions build the parts in parallel against them (Phase 1), one session wires them and makes the suites pass (Phase 2). Debug-info parity, the optimizer and the switch of the default come after.

`direct` is a working name (decision 1).

Contents: [what exists](#what-exists-today) · [1. feasibility and scope](#1-feasibility-and-scope) · [2. architecture](#2-architecture) · [3. interfaces](#3-interfaces-phase-0-lands-these) · [4. measurement](#4-measurement) · [5. correctness](#5-correctness) · [6. stages](#6-stages-and-exit-criteria) · [7. risks and decisions](#7-risks-and-decisions) · [8. briefs](#8-cloud-briefs)

## What exists today

- **IR** (`crates/jaic/src/ir.rs`, `ir/insts.rs`, `ir/func.rs`, `ir/program.rs`). Scalars (`I8 I16 I32 I64 F32 F64 Ptr`) in values defined once; no phis; every local and every aggregate is a stack `Slot`; blocks are in reverse post-order and end in `Jump`, `Branch`, `Switch`, `Ret` or `Unreachable`. 19 instruction kinds, about 60 intrinsics. `Inst` is 24 bytes. No vector types, no thread-local storage, no inline assembly: `#asm` is lowered to scalar IR in sema, and only `Program::module_asm` (`@Module_Asm`) is assembly text.
- **Shape of the IR** (20k-line synthetic, `compile-speed.md`): 164,724 instructions in 1,288 functions; loads, integer constants, stores, binary operations, slot addresses and pointer additions are 83% of them; calls are 2.3%.
- **Backends.** `jaic-llvm` (14.2k lines) writes everything. `jaic-cranelift` (8.8k) writes unoptimized x86-64 and arm64 Linux and macOS and x86-64 Windows MSVC, and hands what it cannot write to LLVM (`Error::Unsupported`, found before any function is compiled). `jaic-tpde` (4.3k, plus vendored C++ in `tpde-sys`) writes unoptimized x86-64 Linux, only by name.
- **Choice** (`generate::with`, `crates/jaic-cli/src/backend/native.rs`): `-backend` or `Build_Backend`, else Cranelift at `-O0` and LLVM above. TPDE is never chosen without its name. (The request said AUTO picks TPDE on x86-64 Linux; the code and `Build_Settings/module.jai` say it does not.)
- **Shared pieces every backend uses:** `jaic::abi` (`classify_arg`, `classify_ret`, `classify_vararg`, `RegBudget`, `SigPlan`: which aggregates travel in which register classes, per convention), `ir::legalize_func` with `Capabilities` (128-bit integers into halves, wide floats into `stdlib/internal/soft-numbers` calls), `ir::NullChecks` (null-check elision), `ir::sink_initializers`, `jaic::pool::units_in_order`, `jaic_native::machine_code` (helper routines as bytes), `jaic::fiber::code` (fiber switch routines as bytes), `jaic_native::link`.
- **Objects.** Cranelift: `cranelift-object` over `object::write`, one object. TPDE: its own ELF writer in C++. LLVM: its own. A planned streaming `jaic-object` crate replaces Cranelift's.
- **Linking.** The system `cc`, Xcode's `ld` directly on a Mac, the Microsoft or MinGW linker, `wasm-ld`.
- **Debug info.** `jaic-dwarf` (1.1k lines, gimli) describes line tables, procedures, scopes, variables, globals and types from `ir::FuncDebug`, `Program::debug_types` and a per-function record (`jaic_dwarf::FuncDebug`: line ranges, frame-pointer offsets of variables). It returns section bytes and relocations, format-neutral. CodeView is `crates/jaic-cranelift/src/codeview.rs` (1.3k lines), tied to `object::write`.
- **Unwind.** Cranelift: `.eh_frame` on Linux, `.pdata`/`.xdata` on Windows, none on macOS (frame pointers). Every backend keeps frame pointers.
- **Interpreter op format** (`interp/code/`). 16-byte `Op`s built per procedure, with frame addresses, constant offsets and small constants folded into loads, stores and arithmetic, compare fused into branch, and slots whose address is never taken promoted to registers (`promote.rs`). Calls and intrinsics run the original IR instruction.
- **Tests.** `cargo nextest run -p jaic-cli --test native <backend>` (corpus, compiler regressions, C ABI fixtures, fibers, examples), `--test debug_info`, `tools/differential/jaic_sweep.py --backend`, `tools/differential/jaic_diff.py` (same output from every backend), `jaigen.py` (generated programs), C ABI fixtures in `tests/compiler/native/c-*` with a generator, `tests/compiler/abi/manifest.txt` (layouts against host headers).
- **Measurement.** `tools/bench/gate.py` (cachegrind instructions and `jaic-alloc` counts against a baseline), `tools/bench/main.py compile --backends ... --count-instructions`, `-timings_raw` (`jaic-codegen-input`, `jaic-codegen-stage`).

## 1. Feasibility and scope

It is feasible, and most of the risk is in breadth, not depth: six native targets, three object formats plus wasm, two debug formats and four unwind formats, each with its own rules and no partial credit. The single-pass compiler itself is the small part.

**What the gain can be.** Code generation is a minority of a debug build. On the 20k synthetic, Cranelift's compile plus jaic's lowering into it are 1,222 M of 2,027 M compiler instructions (60%); the front end and link are the rest. That is about 7,400 compiler instructions per IR instruction. A fused single pass should need a few hundred. So the ceiling is: codegen goes from the largest stage of an unoptimized build to a few percent of it, on every target, and peak memory drops by what Cranelift's function, module and object structures hold. It cannot make the front end or the linker faster, and after it lands the linker is the largest stage of a small build.

**Why the IR suits it.** No phis and locals in slots mean almost every value lives inside one block. Aggregates never sit in registers. Calls pass scalars only, except C calls with by-value aggregates, which `SigPlan` already classifies. `Inst::Loc` gives line rows directly, and a variable is always in memory, so debug info needs no location lists.

### What is hard

| Area | Why | Reuse |
| --- | --- | --- |
| Register allocation | Must be near free and still give tolerable code. Fixed-register instructions (x64 division, shifts, calls) and spills around calls are where bugs hide. | The IR's shape (block-local values). Nothing else. |
| Calling conventions | Four C conventions with variants (System V; Microsoft x64; AAPCS64 on Linux, Apple and Windows; wasm), each with variadic, hidden-pointer and aggregate rules; Apple arm64 stack packing; `%al` for System V variadics. | `jaic::abi` does classification and register budgets. Location assignment is new. |
| Instruction encoding | x86-64's prefixes, ModRM/SIB and immediate forms; arm64's immediates (logical bitmasks, `movz/movk`, page offsets) and branch ranges. Every wrong byte is a miscompile. | None. Checked against an assembler. |
| Relocations and code models | PIC on ELF and Mach-O (GOT, PLT), `__imp_` data on COFF, `adrp` pairs on arm64, branch range on arm64 (128 MiB). | `ir::Reloc`, `Program::referenced_foreigns`. |
| Object files | ELF is simple. Mach-O has section-relative addends, scattered conventions, build versions and the debug-section rule `patch_macho` works around. COFF has `.drectve`, long section names, `SECREL`/`SECTION` pairs. Wasm objects are a different model (types, index spaces, linking and reloc custom sections). | The queued object-writer brief; `object` crate as an independent reader in tests. |
| Debug info | DWARF with stepping, scopes, variables and types, and Mach-O's rules; CodeView records and type streams. | `jaic-dwarf` as is. CodeView moves out of `jaic-cranelift`. |
| Unwind | `.eh_frame`; x64 `UNWIND_INFO`; arm64 Windows packed and unpacked `.xdata`; Mach-O compact unwind. | One fixed frame shape makes each a template. |
| Wasm | Not a register machine: structured control flow from a CFG, locals, a shadow stack for slots, 32- and 64-bit memories. It shares the driver, data, ABI plans and object sink, not the lowering. | `Arch::Wasm` classification. |
| Atomics | x64 `lock` forms; arm64 exclusive-pair loops (baseline) and memory orders. | Semantics in `ir::insts`. |
| SIMD | None in the IR. `ByteLookup`, `SignMask` need short SSE2/NEON sequences or loops; `StringCompare` needs SSE4.2. | `#asm` is already scalar IR. |
| Inline assembly | Only `@Module_Asm` text. Refused; LLVM takes the build. | |
| TLS | None in the IR. Nothing to do. | |
| Wide numbers | `s128`, `float16`, `float128`, x87. | `legalize_func` and the soft-numbers routines, as TPDE uses them. |
| Linking | Stays with the system linker. Our own linker is a separate project (decision 3). | `jaic_native::link`. |

Refused at first, as Cranelift does today (the build goes to LLVM once `direct` is a default; while it is by-name only, it fails): optimized builds, sanitizers, coverage, `-cpu` and target features, LLVM IR or bitcode output, `@Module_Asm`, `StringCompare`, by-value x87 aggregates, MinGW, and targets other than those below.

### Targets

| Target | Format | Convention | Debug | Unwind | Runs in a Linux x86-64 container |
| --- | --- | --- | --- | --- | --- |
| x86-64 Linux (glibc, musl) | ELF | System V | DWARF | `.eh_frame` | yes |
| arm64 Linux (glibc, musl, Android) | ELF | AAPCS64 | DWARF | `.eh_frame` | under `tools/dev/qemu_run.sh` |
| x86-64 macOS | Mach-O | System V | DWARF | compact unwind | no |
| arm64 macOS | Mach-O | AAPCS64 (Apple) | DWARF | compact unwind | no |
| x86-64 Windows MSVC | COFF | Microsoft x64 | CodeView | `.pdata`/`.xdata` | no |
| arm64 Windows MSVC | COFF | AAPCS64 (Windows) | CodeView | arm64 `.pdata`/`.xdata` | no |
| wasm32, wasm64 | wasm object | wasm C ABI | DWARF | none | node's WASI |

Cheap extras: musl and Android come with their ELF target. Not cheap, left to LLVM: MinGW (DWARF in COFF, its own runtime routines), i686, arm32, s390x, powerpc64, AVR.

### Size

Lines of Rust without tests. Tests and fixtures add about half again.

| Component | Lines |
| --- | ---: |
| Interfaces, driver, analysis, symbols, data, frame, shared call lowering, reference allocator, text emitters, harness (Phase 0) | 5,500 |
| x86-64 encoder | 2,500 |
| arm64 encoder | 2,200 |
| x86-64 lowering (instructions, intrinsics, atomics, three OS flavours) | 3,500 |
| arm64 lowering | 3,500 |
| Register allocator | 1,200 |
| Conventions: System V 600, Microsoft x64 400, AAPCS64 with variants 900, wasm 200 | 2,100 |
| Wasm lowering and code emitter | 4,000 |
| ELF 1,200, Mach-O 1,600, COFF 1,300, wasm object 1,500, sink and streaming 800 | 6,400 |
| Unwind: `.eh_frame` 500, x64 Windows 400, arm64 Windows 700, compact unwind 300 | 1,900 |
| DWARF glue over `jaic-dwarf` | 500 |
| CodeView, moved (1,300) and re-seated on the sink | 400 new |
| Integration, refusal scan, CLI, bench and differential hooks | 1,500 |
| Light optimizer (later) | 3,500 |
| **Total new** | **about 39,000** |

It replaces 8.8k lines of Cranelift glue and 4.3k of TPDE glue plus the vendored C++, when those backends go (decision 7).

## 2. Architecture

### Crates

| Crate | Depends on | Holds |
| --- | --- | --- |
| `jaic-object` (new) | nothing | The object sink, the ELF, Mach-O, COFF and wasm writers, and the unwind-table writers. The queued object-writer brief's crate; Cranelift moves onto it later. |
| `jaic-asm` (new) | `jaic-object` (ids and relocation kinds only) | `CodeBuf`, and per ISA an `Emit` trait with two implementations: the binary encoder and a text emitter that prints assembly. |
| `jaic-codeview` (new, moved code) | `jaic`, `jaic-native`, `jaic-dwarf` (record types), `jaic-object` | CodeView sections from the same records DWARF uses. |
| `jaic-dwarf` (exists) | `jaic`, gimli | Unchanged. |
| `jaic-direct` (new) | all of the above, `jaic`, `jaic-native` | The backend: refusal scan, units, symbols, data, per-function lowering, allocator, conventions, debug and unwind records. |
| `jaic-cli`, `jaic-cli-args` | | `-backend direct`, `Build_Backend.DIRECT`. |

`jaic-direct` is linked into `jaic` like Cranelift (no LLVM, no shared library). `jaic-native`, `jaic-llvm`, `jaic-backend`, `jaic-cranelift` and `jaic-tpde` do not change until decision 7.

```
jaic-direct/src/
  lib.rs            emit_objects, Error, CAPABILITIES, supports
  check.rs          everything refused, found before any function is compiled
  units.rs          tasks, the pool, ordered append to the object
  symbols.rs        FuncId / GlobalId / ForeignId / helper -> SymId, names, how each is reached
  data.rs           globals and constants into sections with relocations
  reg.rs            PReg, RegClass, RegSet, RegInfo
  func/analysis.rs  one pass: per value use count, last use, crosses-a-block, lazy kind
  func/cx.rs        FuncCx: value states and the operand API lowering calls
  func/alloc.rs     the register allocator behind FuncCx
  func/frame.rs     slot and spill offsets, FrameLayout
  func/lower.rs     the block and instruction loop, Loc rows, null checks
  func/calls.rs     arguments, results and parameters from a CallPlan
  abi/{mod,sysv,win64,aapcs64,wasm}.rs
  x64/{mod,lower,intrinsics}.rs
  a64/{mod,lower,intrinsics}.rs
  wasm/{mod,lower,cfg,emit}.rs
  debug.rs          per-function records -> DebugWriter
  opt/              later
```

### From IR to bytes, one pass

Per function, on one thread, with scratch memory that is reused for the next function:

1. **Legalize** in place (`ir::legalize_func` with `jaic_direct::CAPABILITIES`): the function is owned by its task (`Program::take_funcs`), so no copy.
2. **Analysis** (`func/analysis.rs`), one walk in block order filling a `Vec<ValInfo>` (8 bytes per value): use count, position of the last use, whether any use is in another block than the definition, and the *lazy kind* of the definition.
3. **Lowering** (`func/lower.rs`), one walk. For each instruction the target's `TargetLower::inst` asks `FuncCx` for its operands and emits the machine instruction through `Emit`, straight into the task's `CodeBuf`. There is no machine IR and no list of instructions to revisit.
4. **Finish**: the frame size is now known; the prologue's placeholder is patched; label fixups are resolved; the function's record (code range, relocations, line rows, frame description, variable homes) is pushed onto the task's chunk.

**Lazy values** are what makes one pass give decent code. A definition is not emitted when every use can absorb it:

| Definition | Absorbed as |
| --- | --- |
| `IConst` that fits the using instruction's immediate | an immediate |
| `SlotAddr` | a frame-pointer address in the load, store, copy or `lea` that uses it |
| `GlobalAddr`, `FuncAddr` of a local symbol | a pc-relative address |
| `PtrAdd` of a base and a constant, used by loads and stores in the same block | a displacement |
| `Cmp` whose only use is the block's `Branch` | a compare-and-branch |

These are the folds `interp/code/build.rs` makes for the interpreter. The interpreter's `Op` array itself is not used as input: it is a second IR (which the goal rules out), its registers are 64-bit words with masks, and calls and intrinsics are not in it. What is shared is the analysis: Phase 2 moves the use counting and "may this fold" rules both need into `ir::analysis`, so the interpreter and this backend read one definition.

**Jai-specific patterns** the lowering is written around:

- `SlotAddr` + `Load`/`Store` is the commonest pair; it is one instruction with a frame address.
- `Copy` and `Zero` of a known small size (string and array views are 16 bytes, `Any` 16, `Source_Code_Location` and context-sized records larger) are unrolled moves up to a threshold, then `rep movsb`/`rep stosb` on x64 or a pair loop on arm64, then a `memcpy` call.
- `BoundsCheck`, null checks, cast and overflow checks: the failing side is emitted out of line at the end of the function, so the hot path is a compare and a not-taken branch. Null checks use `ir::NullChecks`.
- The context pointer is the first argument of nearly every call and is reloaded from its slot; it stays in its slot and is loaded straight into the argument register.
- A procedure's several scalar results use the two integer and two float return registers and then a hidden pointer, as TPDE does.
- Stack-trace bookkeeping (`Func::trace`) is stores to trusted addresses: no null checks, frame addressing.
- `Switch` on dense enum values becomes a jump table in read-only data.

### Register allocator: greedy, block-local, in the same pass

- Registers hold values only inside a block. A value used in another block than its definition (`ValInfo::crosses`) gets a frame home and is stored there at its definition; other blocks load it. At a block boundary every register is free. This is why no liveness analysis over the CFG, no loop analysis and no interval list are needed: the IR has no phis and keeps locals in slots, so such values are few (parameters, and addresses computed in a dominating block).
- Inside a block allocation is greedy and forward: an operand already in a register is used there; a result takes a free register, or the register of an operand that dies at this instruction (two-address forms on x64 for free). When none is free, the value whose next use is farthest is spilled; "farthest" is approximated by last-use position, which the analysis already has.
- Only caller-saved registers are allocated. At a call, values still needed afterwards are stored to their homes. So no function saves a callee-saved register, the prologue is the same in every function, and each unwind table has one shape.
- Fixed registers (x64 `rdx:rax` for division, `cl` for shifts, argument and result registers) are taken through `FuncCx::use_reg_in`, `def_in` and `clobber`, which evict.

Why not linear scan: it needs live intervals, hence a liveness pass over the CFG and a second walk to rewrite, to improve code that in this IR is mostly loads and stores of slots anyway. It becomes worth it only after slots are promoted to values, which is the optimizer's job; the optimizer adds a cross-block allocation for promoted slots behind the same `FuncCx` API (stage E).

### Frame

`push fp; mov fp, sp; sub sp, N` (arm64: `stp x29, x30; mov x29, sp; sub sp`). Slots, spill homes and outgoing stack arguments are at fixed offsets from the frame pointer or stack pointer; `N` is patched when the function ends. Over-aligned slots (more than 16) round their address up in a larger slot, as Cranelift's backend does. Windows frames over a page probe each page. No red zone.

### Encoders

One trait per ISA (`jaic_asm::x64::Emit`, `jaic_asm::a64::Emit`), one method per instruction form the lowering uses, typed operands, no instruction enum in between. Two implementations each:

- `Asm`: writes bytes into a `CodeBuf`. This is the product.
- `Text`: prints assembly a C driver can assemble. It is the test seam (a lowering session can run programs before any encoder or object writer exists) and later serves a listing option.

Lowering is generic over the trait and monomorphized, so the product pays nothing for the seam.

### Objects, debug info, unwind

- **`ObjectSink`** (section [3.1](#31-jaic-object-sink-writers-unwind)): append-only sections, interned symbols, fixed-size relocation records. Writers stream section bytes and relocations (to per-section temp files, as the queued brief says) and lay the file out at `finish`. A pc-relative reference to a symbol defined in the same section is resolved by the writer and never becomes a relocation record, when the format lets sections be treated as indivisible (ELF without function sections, COFF, Mach-O without `MH_SUBSECTIONS_VIA_SYMBOLS`). Function relocations are the largest item in the queued brief's memory table; this removes most of them and gives the linker less to do.
- **Debug info** goes through one `DebugWriter` trait with two implementations: DWARF (`jaic-dwarf`, unchanged) and CodeView (`jaic-codeview`). The backend's whole duty is the per-function record: line rows from `Inst::Loc`, and for each `DebugVar` a frame-pointer offset. Because variables are always in memory at a fixed offset, a variable is valid from the end of the prologue to the return.
- **Unwind** goes through `UnwindWriter`, fed one `FrameDesc` per function.

### Wasm

Its own lowering in `wasm/`, sharing the driver, symbols, data, `SigPlan` and the sink. Each IR value is a wasm local unless it is lazy or used once immediately; slots live on a shadow stack in linear memory (`__stack_pointer`); control flow is rebuilt from the CFG with the dominator-tree method (the IR's CFG is reducible: Jai has no `goto`); `Ptr` is `i32` or `i64` by memory width. No register allocator.

### Parallelism and memory

- Functions are split into tasks of about 2,000 IR instructions, largest first, on `jaic::pool::units_in_order` (what the Cranelift backend does today). Each task owns a `Scratch` (analysis vectors, value states, label and fixup lists) and a `CodeChunk`; nothing is allocated per function once those have grown.
- The calling thread appends each finished chunk to the text section in task order, so the object is the same for any thread count, and frees the chunk. Each `Func` is released (`Func::release_body`) when compiled.
- Data is written and `Program::release_globals` called before the first function is compiled.
- Symbols are not a map: `SymId` of a function is a base plus its index. Names of internal functions are formatted when the symbol table is written.
- Peak memory of code generation is then the object's temp files' buffers, the per-task scratch (largest function), the debug records (12 bytes per line row), and what `jaic-dwarf` builds.

## 3. Interfaces (Phase 0 lands these)

Rules that hold across all of them:

- **Errors.** Leaf crates return their own error enums; nothing panics on input it was given through a public function, except by `assert!` on a documented precondition. `jaic-direct` has `Error::{Unsupported { what, place }, Failed(String)}`, the same shape as `jaic_cranelift::Error`. Every `Unsupported` is found by `check::scan` before a function is compiled; lowering then asserts.
- **Ownership.** Encoders borrow a `CodeBuf`; they own nothing. A task owns its `Func`s, its `Scratch` and its `CodeChunk`. The sink is owned by the calling thread and is not `Sync`. `&Program` and `&Symbols` are shared and read-only while functions compile.
- **Determinism.** No hash-map iteration decides output order. Same program, same bytes, for any `-threads`.
- **No `unsafe`** in the new crates.

### 3.1 `jaic-object`: sink, writers, unwind

```rust
pub enum Format { Elf, MachO, Coff, Wasm }
pub enum Machine { X64, A64, Wasm32, Wasm64 }

pub struct ObjectSpec {
    pub format: Format,
    pub machine: Machine,
    /// Mach-O: the minimum macOS recorded in the build version.
    pub macos_min: Option<(u16, u16)>,
    /// ELF: one section per function, so the writer resolves nothing itself.
    pub function_sections: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] pub struct SectionId(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] pub struct SymId(pub u32);

pub enum SectionKind<'a> {
    Text, ReadOnly, ReadOnlyRelocated, Data, Bss,
    /// `.debug_*` / `__DWARF,__debug_*` / wasm custom sections, by DWARF name without the dot.
    Dwarf(&'a str),
    CodeViewSymbols, CodeViewTypes,
    EhFrame, Pdata, Xdata, CompactUnwind,
    /// COFF `.drectve`.
    Directives,
    /// `@Section(".name")`.
    Named { name: &'a str, code: bool, writable: bool },
}

pub enum Binding { Local, Global, Hidden, Weak }
pub enum SymKind { Func, Data }

pub enum RelocTarget { Sym(SymId), Section(SectionId) }

/// What a field must hold, independent of the format. S: the target's address, A: the addend,
/// P: the address of the field itself.
pub enum RelocKind {
    Abs64, Abs32,                 // S + A
    Rel32,                        // S + A - P (data to code, `.eh_frame`)
    X64Pc32,                      // S + A - P; the caller passes A = -4 for a field that ends its instruction
    X64Plt32,                     // the same, for a call or jump to a procedure
    X64GotPcRel,                  // address of S's GOT entry + A - P (`mov reg, [rip+..]`, relaxable)
    A64Call26, A64Jump26,
    A64Page21, A64PageOff12 { scale: u8 },      // adrp + add / load with a scaled offset
    A64GotPage21, A64GotPageOff12,
    CoffImageRel32,               // S + A - image base (`.pdata`)
    CoffSecRel32, CoffSection16,  // CodeView addresses
    WasmFuncIndexLeb, WasmTableIndexSleb, WasmTableIndexI32, WasmTableIndexI64,
    WasmMemAddrLeb, WasmMemAddrSleb, WasmMemAddrI32, WasmMemAddrI64,
    WasmTypeIndexLeb, WasmGlobalIndexLeb, WasmFuncOffsetI32, WasmSectionOffsetI32,
}

pub enum ObjectError {
    Io { path: PathBuf, source: std::io::Error },
    /// The format has no relocation for `kind` on this machine.
    NoRelocation { kind: RelocKind, format: Format, machine: Machine },
    /// A resolved or implicit value does not fit its field.
    OutOfRange { section: String, offset: u64 },
    /// A symbol used by a relocation was never defined and is not `Global` or `Weak`.
    Undefined(String),
}

pub trait ObjectSink {
    fn spec(&self) -> &ObjectSpec;
    /// The section of `kind`, made on first use. Asking twice gives the same id.
    fn section(&mut self, kind: SectionKind<'_>, align: u32) -> SectionId;
    /// Pads to `align`, appends, returns the offset of the first byte. Offsets never move.
    fn append(&mut self, section: SectionId, bytes: &[u8], align: u32) -> u64;
    /// The same for zero bytes (`Bss`: no file bytes).
    fn append_zero(&mut self, section: SectionId, size: u64, align: u32) -> u64;
    /// Declares a symbol by its source-level name. The writer adds the format's decoration
    /// (Mach-O's leading underscore).
    fn symbol(&mut self, name: &str, binding: Binding, kind: SymKind) -> SymId;
    /// A run of `count` local symbols whose names are asked for only when the symbol table is
    /// written (`name(i, &mut String)`), and only for those that end up in it.
    fn local_symbols(&mut self, count: u32, kind: SymKind, name: Box<dyn Fn(u32, &mut String) + '_>) -> SymId;
    fn define(&mut self, sym: SymId, section: SectionId, offset: u64, size: u64);
    /// The field at `offset` must hold zero bytes; the writer stores implicit addends itself.
    fn reloc(&mut self, section: SectionId, offset: u64, kind: RelocKind, target: RelocTarget, addend: i64);
    /// Wasm only: the signature of a function symbol. Other writers ignore it.
    fn wasm_signature(&mut self, sym: SymId, params: &[WasmTy], results: &[WasmTy]);
    /// Lays out and writes the file. Errors found here: undefined locals, out-of-range fields.
    fn finish(self: Box<Self>, path: &Path) -> Result<(), ObjectError>;
}

/// The writer for `spec`. `scratch` is where section bytes are spooled.
pub fn create<'a>(spec: ObjectSpec, scratch: &Path) -> Result<Box<dyn ObjectSink + 'a>, ObjectError>;
```

What the caller may assume: an offset returned by `append` is final; a `SymId` is valid until `finish`; relocations may be added in any order and to bytes appended earlier. What a writer may assume: every relocated field is zero and inside appended bytes; `define` is called at most once per symbol; one `append` to `Text` followed by `define(Func)` over exactly that range is one function (the wasm writer relies on it). A writer may resolve a same-section pc-relative relocation itself (see [objects](#objects-debug-info-unwind)); callers must not depend on whether it does.

A second sink, `jaic_object::text::AsmSink`, writes a `.s` file (sections, `.byte` runs, symbol definitions, `.quad sym+addend` and the like for relocations, and raw text lines for code through `fn raw(&mut self, section, text: &str)`). It is how tests assemble with the C driver before the binary writers exist, and how writers are compared with an independent assembler afterwards.

**Unwind.**

```rust
/// The frame of one function. Every `direct` function has this shape; the optimizer may add saves.
pub struct FrameDesc {
    pub func: SymId,
    pub code_len: u32,
    /// Code offsets just after: the push of the frame record, the frame-pointer set, the stack adjustment.
    pub after_push: u8, pub after_set_fp: u8, pub prologue_len: u8,
    /// Bytes subtracted from the stack pointer after the frame record.
    pub frame_size: u32,
    /// Callee-saved registers stored in the frame: (hardware number, offset below the frame pointer).
    pub saved: Vec<(u8, u32)>,
    /// A leaf written as bytes (helpers): no frame at all.
    pub frameless: bool,
}

pub trait UnwindWriter {
    fn function(&mut self, frame: &FrameDesc);
    /// Writes the sections and their relocations into `object`.
    fn finish(self: Box<Self>, object: &mut dyn ObjectSink) -> Result<(), ObjectError>;
}

/// `.eh_frame` for ELF, `.pdata`/`.xdata` for COFF, `__compact_unwind` for Mach-O; `None` for wasm.
pub fn unwind_writer(spec: &ObjectSpec) -> Option<Box<dyn UnwindWriter>>;
```

### 3.2 `jaic-asm`: buffer and emitters

```rust
pub struct CodeBuf { /* bytes, labels, fixups, relocs */ }
#[derive(Clone, Copy)] pub struct Label(u32);
pub struct CodeReloc { pub at: u32, pub kind: RelocKind, pub sym: SymId, pub addend: i64 }
pub enum AsmError {
    /// A label was used and never bound.
    Unbound(Label),
    /// A branch or literal cannot reach its label (arm64 conditional: 1 MiB; unconditional: 128 MiB).
    OutOfRange { at: u32, label: Label },
}

impl CodeBuf {
    pub fn new() -> CodeBuf;
    /// Empties it and keeps the capacity.
    pub fn clear(&mut self);
    pub fn pos(&self) -> u32;
    pub fn bytes(&self) -> &[u8];
    pub fn relocs(&self) -> &[CodeReloc];
    pub fn label(&mut self) -> Label;
    pub fn bind(&mut self, label: Label);
    pub fn patch_u32(&mut self, at: u32, value: u32);
    /// Resolves the fixups of labels made since `mark`. Called once per function.
    pub fn resolve(&mut self, mark: u32) -> Result<(), AsmError>;
}
```

`x64::Emit` (the arm64 trait has the same groups with its own forms). Operand types: `Gpr`, `Xmm` (hardware numbers), `Size::{B1,B2,B4,B8}`, `Cond`, `Mem { base: Base, index: Option<(Gpr, Scale)>, disp: i32 }` with `Base::{Reg(Gpr), Rip(SymId)}`.

```rust
pub trait Emit {
    fn pos(&self) -> u32;
    fn label(&mut self) -> Label;
    fn bind(&mut self, label: Label);
    // moves
    fn mov_rr(&mut self, size: Size, dst: Gpr, src: Gpr);
    fn mov_ri(&mut self, size: Size, dst: Gpr, imm: i64);          // shortest form, xor for 0 is the caller's choice
    fn mov_rm(&mut self, size: Size, dst: Gpr, src: &Mem);
    fn mov_mr(&mut self, size: Size, dst: &Mem, src: Gpr);
    fn mov_mi(&mut self, size: Size, dst: &Mem, imm: i32);
    fn movzx_rr(&mut self, from: Size, dst: Gpr, src: Gpr);       fn movzx_rm(&mut self, from: Size, dst: Gpr, src: &Mem);
    fn movsx_rr(&mut self, from: Size, to: Size, dst: Gpr, src: Gpr); fn movsx_rm(&mut self, from: Size, to: Size, dst: Gpr, src: &Mem);
    fn lea(&mut self, dst: Gpr, src: &Mem);
    // integer
    fn alu_rr(&mut self, op: Alu, size: Size, dst: Gpr, src: Gpr); // Alu: Add Or Adc Sbb And Sub Xor Cmp
    fn alu_ri(&mut self, op: Alu, size: Size, dst: Gpr, imm: i32);
    fn alu_rm(&mut self, op: Alu, size: Size, dst: Gpr, src: &Mem);
    fn alu_mr(&mut self, op: Alu, size: Size, dst: &Mem, src: Gpr);
    fn alu_mi(&mut self, op: Alu, size: Size, dst: &Mem, imm: i32);
    fn test_rr(&mut self, size: Size, a: Gpr, b: Gpr);            fn test_ri(&mut self, size: Size, a: Gpr, imm: i32);
    fn imul_rr(&mut self, size: Size, dst: Gpr, src: Gpr);        fn imul_rri(&mut self, size: Size, dst: Gpr, src: Gpr, imm: i32);
    fn mul_r(&mut self, size: Size, src: Gpr);                    fn imul_r(&mut self, size: Size, src: Gpr);   // rdx:rax
    fn div_r(&mut self, size: Size, src: Gpr);                    fn idiv_r(&mut self, size: Size, src: Gpr);
    fn sign_extend_acc(&mut self, size: Size);                    // cbw / cwd / cdq / cqo
    fn neg_r(&mut self, size: Size, r: Gpr);                      fn not_r(&mut self, size: Size, r: Gpr);
    fn shift_ri(&mut self, op: Shift, size: Size, r: Gpr, count: u8);  // Shift: Shl Shr Sar Rol Ror
    fn shift_cl(&mut self, op: Shift, size: Size, r: Gpr);
    fn bswap(&mut self, size: Size, r: Gpr);                      fn bsf(&mut self, size: Size, dst: Gpr, src: Gpr);
    fn bsr(&mut self, size: Size, dst: Gpr, src: Gpr);
    fn setcc(&mut self, cond: Cond, dst: Gpr);                    fn cmovcc(&mut self, cond: Cond, size: Size, dst: Gpr, src: Gpr);
    // control
    fn jmp(&mut self, to: Label);                                 fn jcc(&mut self, cond: Cond, to: Label);
    fn jmp_r(&mut self, r: Gpr);                                  fn jmp_m(&mut self, m: &Mem);
    fn call_sym(&mut self, sym: SymId, kind: RelocKind);          fn call_r(&mut self, r: Gpr);
    fn call_m(&mut self, m: &Mem);
    fn ret(&mut self);                                            fn push(&mut self, r: Gpr);   fn pop(&mut self, r: Gpr);
    fn ud2(&mut self);                                            fn int3(&mut self);           fn nop(&mut self, bytes: u8);
    /// `sub rsp, imm32` with a four-byte immediate; returns the immediate's offset for `CodeBuf::patch_u32`.
    fn sub_rsp_patchable(&mut self) -> u32;
    // symbols: each records a `CodeReloc`
    fn lea_sym(&mut self, dst: Gpr, sym: SymId, addend: i32);     // lea dst, [rip + sym + addend]
    fn mov_got(&mut self, dst: Gpr, sym: SymId);                  // mov dst, [rip + sym@GOTPCREL]
    // scalar float (Prec: F32 F64)
    fn fmov_rr(&mut self, p: Prec, dst: Xmm, src: Xmm);           fn fmov_rm(&mut self, p: Prec, dst: Xmm, src: &Mem);
    fn fmov_mr(&mut self, p: Prec, dst: &Mem, src: Xmm);
    fn farith(&mut self, op: FArith, p: Prec, dst: Xmm, src: Xmm); // Add Sub Mul Div Sqrt
    fn fcmp(&mut self, p: Prec, a: Xmm, b: Xmm);                  // ucomis
    fn fbits_to_gpr(&mut self, p: Prec, dst: Gpr, src: Xmm);      fn fbits_from_gpr(&mut self, p: Prec, dst: Xmm, src: Gpr);
    fn cvt_int_to_f(&mut self, int: Size, p: Prec, dst: Xmm, src: Gpr);
    fn cvt_f_to_int_trunc(&mut self, p: Prec, int: Size, dst: Gpr, src: Xmm);
    fn cvt_f_to_f(&mut self, from: Prec, dst: Xmm, src: Xmm);
    fn fxor(&mut self, p: Prec, dst: Xmm, src: Xmm);              fn fand_m(&mut self, p: Prec, dst: Xmm, mask: &Mem);
    fn fxor_m(&mut self, p: Prec, dst: Xmm, mask: &Mem);
    // 16-byte moves for by-value pieces and SSE2 intrinsics
    fn movdqu_rm(&mut self, dst: Xmm, src: &Mem);                 fn movdqu_mr(&mut self, dst: &Mem, src: Xmm);
    fn pmovmskb(&mut self, dst: Gpr, src: Xmm);
    // atomics and string instructions
    fn lock_cmpxchg(&mut self, size: Size, dst: &Mem, src: Gpr);  fn xchg_mr(&mut self, size: Size, dst: &Mem, src: Gpr);
    fn lock_xadd(&mut self, size: Size, dst: &Mem, src: Gpr);     fn lock_alu_mr(&mut self, op: Alu, size: Size, dst: &Mem, src: Gpr);
    fn rep_movsb(&mut self);                                      fn rep_stosb(&mut self);
    // machine instructions
    fn pause(&mut self); fn fence(&mut self, kind: Fence); fn prefetch(&mut self, hint: Prefetch, m: &Mem);
    fn cpuid(&mut self); fn xgetbv(&mut self); fn rdtsc(&mut self); fn rdtscp(&mut self);
    fn rdrand(&mut self, size: Size, dst: Gpr); fn rdseed(&mut self, size: Size, dst: Gpr); fn syscall(&mut self);
    fn sha(&mut self, op: ShaOp, dst: Xmm, src: Xmm);
}
```

`a64::Emit` has: `mov_rr`, `mov_imm` (the `movz`/`movn`/`movk` sequence), `load`/`store` with `Mem::{BaseOff, BaseIndex, PrePost}` and a scaled or unscaled offset chosen by the encoder, `ldp`/`stp`, `add`/`sub` register and immediate with and without flags, logical register and immediate (the encoder reports through `fn logical_imm_ok(size, value) -> bool` whether a bitmask immediate exists), `madd`, `msub`, `sdiv`, `udiv`, `umulh`, `smulh`, variable and immediate shifts, `ubfm`/`sbfm` extensions, `clz`, `rbit`, `rev`, `csel`, `cset`, `b`, `b.cond`, `cbz`/`cbnz`, `tbz`/`tbnz`, `br`, `blr`, `bl_sym`, `ret`, `adrp_add_sym`, `adrp_ldr_got`, scalar float moves, arithmetic, compares, conversions, `fmadd`, `frint*`, `fabs`, `fneg`, `fsqrt`, `fmov` between register files, `ldxr`/`stxr`/`ldaxr`/`stlxr`, `dmb`, `yield`, `mrs cntvct_el0`, `brk`, 16-byte `ldr`/`str` of `q` registers, `cnt`/`addv` for popcount, the SHA instructions, and `sub_sp_patchable`. Conditional branches out of range are the lowering's concern: it emits the inverted branch over an unconditional one when a function is larger than 1 MiB (`CodeBuf::resolve` reports the rest).

What the lowering may assume: every method emits exactly one instruction (`mov_imm` on arm64: up to four), in the order called, and never fails; an operand the form cannot encode is a precondition violation checked by `debug_assert!`. What the encoder may assume: operands satisfy the documented ranges, which the lowering checks with the `*_ok` helpers the trait's module exports (`imm32_ok`, `logical_imm_ok`, `load_offset_ok`).

`Text<'a>` implements the same trait and prints GNU syntax to a `String`, naming symbols through `&'a dyn Fn(SymId) -> &'a str`.

### 3.3 `jaic-direct`: registers, values, allocator

```rust
/// A machine register: 0..=31 general, 32..=63 float or vector; the hardware number is `index() & 31`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub struct PReg(u8);
pub enum RegClass { Int, Float }
#[derive(Clone, Copy)] pub struct RegSet(u64);

pub struct RegInfo {
    /// Registers the allocator may hand out, in preference order. All are caller-saved.
    pub allocatable: [&'static [PReg]; 2],
    /// Reserved for the lowering's own use inside one instruction; never allocated.
    pub scratch: [PReg; 2],
    pub frame: PReg, pub stack: PReg,
}

pub enum Src { Reg(PReg), Imm(i64) }
pub enum AddrBase { Reg(PReg), Frame, Sym(SymId) }
/// `base + index << shift + disp`. `Frame`: `disp` is from the frame pointer and already final.
pub struct Addr { pub base: AddrBase, pub index: Option<(PReg, u8)>, pub disp: i32 }

/// The moves the allocator needs from a target, to spill, reload and shuffle.
pub trait Moves {
    fn mov(&mut self, ty: Ty, dst: PReg, src: PReg);
    fn load_const(&mut self, ty: Ty, dst: PReg, bits: u64);
    fn load_frame(&mut self, ty: Ty, dst: PReg, disp: i32);
    fn store_frame(&mut self, ty: Ty, disp: i32, src: PReg);
    fn lea(&mut self, dst: PReg, addr: &Addr);
}

/// Which immediates and address shapes the using instruction takes; the target answers.
pub trait Fits { fn imm(&self, value: i64) -> bool; fn disp(&self, disp: i64) -> bool; fn index(&self) -> bool; }

impl<'f> FuncCx<'f> {
    pub fn func(&self) -> &'f Func;
    pub fn ty(&self, v: Val) -> Ty;
    /// `v` in a register of its class. It stays there until `end_inst`.
    pub fn use_reg(&mut self, m: &mut impl Moves, v: Val) -> PReg;
    /// `v` in exactly `r`; whatever was there is moved or spilled.
    pub fn use_reg_in(&mut self, m: &mut impl Moves, v: Val, r: PReg);
    /// `v` as an immediate when it is a constant that `fits`, else as `use_reg`.
    pub fn use_src(&mut self, m: &mut impl Moves, v: Val, fits: &impl Fits) -> Src;
    /// The address `v` holds, folded as far as `fits` allows (frame, symbol, base plus displacement).
    pub fn use_addr(&mut self, m: &mut impl Moves, v: Val, fits: &impl Fits) -> Addr;
    /// A register for the result `v`.
    pub fn def_reg(&mut self, m: &mut impl Moves, v: Val) -> PReg;
    /// A register that holds `operand`'s value now and is `v`'s from here on: `operand`'s own when it
    /// dies at this instruction, else a copy. For two-address instructions.
    pub fn def_reuse(&mut self, m: &mut impl Moves, v: Val, operand: Val) -> PReg;
    /// `v` is in `r` after this instruction (a call's result, `rax` after a division).
    pub fn def_in(&mut self, m: &mut impl Moves, v: Val, r: PReg);
    /// Frees `set`: values in them that are still needed go to their homes.
    pub fn clobber(&mut self, m: &mut impl Moves, set: RegSet);
    /// A register free until `end_inst`, beyond the two reserved scratch registers.
    pub fn temp(&mut self, m: &mut impl Moves, class: RegClass) -> PReg;
    /// Releases this instruction's registers and frees values whose last use it was.
    pub fn end_inst(&mut self);
    /// Whether `v`'s definition is absorbed by its uses, so the target emits nothing for it.
    pub fn is_lazy(&self, v: Val) -> bool;
    pub fn slot(&self, slot: SlotId) -> Addr;
    /// The home of a value that must be in memory (a `DebugVar` address that is not a slot).
    pub fn home(&mut self, v: Val) -> i32;
    pub fn block_label(&self, block: BlockId) -> Label;
}
```

Invariants the allocator keeps and targets rely on: a register returned for an operand or result of the current instruction is not handed out again before `end_inst`; at a block's first instruction no register holds a value; a value with `ValInfo::crosses` is in its home from the instruction after its definition; `clobber` followed by `def_in` is how every call and fixed-register instruction is written. What the allocator relies on: the target calls `end_inst` once per IR instruction (the driver does it), and emits the moves it is asked for in the order asked.

Phase 0 lands a **reference allocator** behind this API: every value has a home, `use_reg` loads it into the next of a small ring of registers, `def_reg` stores at `end_inst`, nothing is lazy. It is slow and obviously correct, and it is what the lowering sessions run on until the real allocator replaces it. It stays in the tree as the comparison for the allocator's tests.

### 3.4 `jaic-direct`: target lowering

```rust
pub trait TargetLower: Moves {
    fn reg_info(&self) -> &'static RegInfo;
    /// Why this target cannot compile `inst`, if it cannot. `check::scan` asks for every instruction.
    fn refuses(func: &Func, inst: &Inst, target: Target) -> Option<String> where Self: Sized;
    /// The prologue with a patchable frame size, and incoming parameters bound per `plan`.
    fn begin(&mut self, cx: &mut FuncCx<'_>, plan: &CallPlan);
    fn inst(&mut self, cx: &mut FuncCx<'_>, inst: &Inst);          // everything but Call, Intrinsic, Loc
    fn intrinsic(&mut self, cx: &mut FuncCx<'_>, inst: &IntrinsicInst);
    /// `next` is the block emitted after this one, for fall-through.
    fn term(&mut self, cx: &mut FuncCx<'_>, term: &Term, next: Option<BlockId>);
    // pieces `func/calls.rs` builds calls and returns from
    fn store_stack_arg(&mut self, ty: Ty, sp_offset: u32, src: Src);
    fn copy_bytes(&mut self, cx: &mut FuncCx<'_>, dst: &Addr, src: &Addr, size: u64);
    fn load_piece(&mut self, piece: PieceTy, dst: PReg, addr: &Addr);
    fn store_piece(&mut self, piece: PieceTy, addr: &Addr, src: PReg);
    fn call(&mut self, target: CallTarget, plan: &CallPlan);      // CallTarget: Sym(SymId, SymAccess) | Reg(PReg)
    fn ret(&mut self);                                             // epilogue and return
    /// Out-of-line code (failed checks), then the frame-size patch. Returns what the tables need.
    fn end(&mut self, cx: &mut FuncCx<'_>, frame: &FrameLayout) -> FrameDesc;
    /// Where the function's code is, and its relocations.
    fn code(&mut self) -> &mut CodeBuf;
}
```

`func/lower.rs` owns the loop: block labels, `Inst::Loc` to line rows (`(code offset, index into the function's SrcLoc table)`), `NullChecks`, calling `inst`/`intrinsic`/`term`, `end_inst`. `func/calls.rs` owns argument order, the parallel move into argument registers, by-value copies, the hidden result pointer, and binding results, all from a `CallPlan`; the target only supplies the pieces above. So a convention and a target never know about each other.

`symbols.rs` answers how a symbol is reached, so targets do not look at the OS:

```rust
pub enum SymAccess { Direct, Got, DllImport }     // DllImport: through `__imp_name`
impl Symbols {
    pub fn func(&self, id: FuncId) -> SymId;      // base + index, no lookup
    pub fn global(&self, id: GlobalId) -> SymId;
    pub fn foreign(&self, id: ForeignId) -> (SymId, SymAccess);
    pub fn helper(&self, helper: Helper) -> SymId;
}
```

### 3.5 `jaic-direct`: conventions

```rust
pub enum ArgLoc {
    Reg(PReg),
    /// Bytes from the stack pointer at the call instruction.
    Stack { offset: u32 },
}

pub enum ArgPlan {
    Scalar { ty: Ty, loc: ArgLoc },
    /// A by-value aggregate in pieces; the IR argument is its address.
    Pieces(Vec<(Piece, ArgLoc)>),
    /// A by-value aggregate copied into the outgoing argument area.
    StackCopy { offset: u32, size: u32, align: u32 },
    /// A caller copy whose address is passed.
    Indirect { loc: ArgLoc, size: u32, align: u32 },
    /// The IR out-pointer of an aggregate result: not passed (it is `CallPlan::sret` or the
    /// memory the result registers are stored to).
    Dropped,
}

pub enum RetPlan {
    /// Scalar results in registers, in order; results past `in_regs.len()` come back through `spill`.
    Scalars { in_regs: Vec<PReg>, spill: Option<ArgLoc> },
    /// A C aggregate in register pieces, stored through the IR out-pointer.
    Pieces(Vec<(Piece, PReg)>),
    /// Through the hidden pointer, passed in `loc` and returned in `returned_in`.
    Sret { loc: ArgLoc, returned_in: Option<PReg> },
    /// x87 `st(0)`: refused in the first version.
    X87,
}

pub struct CallPlan {
    pub args: Vec<ArgPlan>,
    pub ret: RetPlan,
    /// Outgoing argument bytes, including Win64's 32 bytes of home space, rounded to the stack alignment.
    pub stack_bytes: u32,
    /// System V variadic: `al` holds the number of vector registers used.
    pub vector_count_in_al: Option<u8>,
    /// Registers a call destroys.
    pub clobbers: RegSet,
}

pub trait CallConv: Sync {
    /// The locations for `sig`, both for a call and for the callee's parameters. `plan` is
    /// `jaic::abi::SigPlan::new(sig, arch, layout)`. For a `Conv::Jai` signature `plan` has no
    /// aggregates, and scalar results beyond the return registers get `RetPlan::Scalars::spill`.
    fn plan(&self, sig: &Sig, plan: &SigPlan) -> CallPlan;
    fn stack_align(&self) -> u32;
}

pub fn call_conv(arch: jaic::abi::Arch, apple: bool) -> &'static dyn CallConv;
```

Plans are made once per distinct `Sig` per task and cached by pointer identity of the callee's signature (`FuncId` and `ForeignId` index a `Vec<Option<Box<CallPlan>>>`; indirect calls use a small map keyed by `Sig`). Phase 0 lands scalar-only versions of all four conventions (registers in order, then the stack), which is all `Conv::Jai` code needs; the Phase 1 convention parts add aggregates, variadics, hidden pointers and the variants.

### 3.6 Debug-info writer

```rust
pub trait DebugWriter {
    /// One compiled function. `record` is `jaic_dwarf::FuncDebug`: SrcLoc table, code ranges with
    /// their SrcLoc, each variable's frame-pointer offset and whether that holds its address,
    /// code size, frame size.
    fn function(&mut self, sym: SymId, external: bool, record: jaic_dwarf::FuncDebug);
    /// Describes the functions seen and the program's globals, and writes the sections into `object`.
    fn finish(self: Box<Self>, program: &Program, globals: &dyn Fn(GlobalId) -> Option<SymId>,
              object: &mut dyn ObjectSink) -> Result<(), String>;
}
pub fn debug_writer(target: Target, producer: &str) -> Box<dyn DebugWriter>;   // DWARF, or CodeView on Windows MSVC
```

The writer may assume ranges are in address order and cover only code of that function, and that a variable's offset is valid from `prologue_len` to the end. The backend may assume the writer reads nothing of a `Func` body (bodies are released before `finish`).

### 3.7 Backend entry and the test harness

```rust
pub const CAPABILITIES: jaic::ir::Capabilities;     // as TPDE's: halves and soft routines
pub fn supports(target: Target) -> bool;
pub fn emit_objects(program: &mut Program, options: &Options, path: &Path) -> Result<Vec<PathBuf>, Error>;
```

`test-support` gains a `direct` module (feature `direct`):

```rust
pub enum Via { /// `Text` emitters and `AsmSink`, assembled and linked by the C driver.
               TextAsm,
               /// The binary encoders and object writers, linked by jaic's linker.
               Objects }
pub enum Input<'a> { Jai(&'a Path), Program(jaic::ir::Program) }
pub struct Ran { pub status: Status, pub stdout: String, pub stderr: String }

/// Builds `input` for `target` and runs it: natively when `target` is the host, under
/// `tools/dev/qemu_run.sh` for another Linux CPU, under node's WASI for wasm.
/// Errors: a missing tool is `Err` with the install command, never a skip.
pub fn run(input: Input<'_>, target: Target, via: Via) -> Result<Ran, String>;
/// Builds only, and returns the object for read-back checks. For targets this host cannot run.
pub fn build(input: Input<'_>, target: Target, via: Via) -> Result<PathBuf, String>;
/// Runs `input` in the interpreter and through `run`, and fails with both outputs when they differ.
pub fn same_as_interp(input: Input<'_>, target: Target, via: Via);
```

A target the host cannot run has no run test there by design; it has `build` plus read-back checks, and its run tests are the same functions on a host that can (CI's macOS and Windows legs).

### 3.8 Changes Phase 0 made to the signatures above

The signatures above were the contract; where one could not work it was changed. The code is the truth; these are the differences.

1. `ObjectSink` is `ObjectSink<'a>`; `local_symbols` takes `Box<dyn Fn(u32, &mut String) + 'a>`; `create<'a>` returns `Box<dyn ObjectSink<'a> + 'a>`; `UnwindWriter::finish` takes `&mut dyn ObjectSink<'_>`. The name closure has to be stored, and its lifetime was tied to `&mut self`.
2. `unwind_writer` returns `Result<Option<Box<dyn UnwindWriter>>, ObjectError>`: `Err` names the missing writer, `Ok(None)` is wasm. `ObjectError::Missing { what }` is new.
3. `ObjectSink::raw(section, text) -> Result<u64, ObjectError>` is new, for the text sink (`AsmSink`); binary writers answer `Missing`. `wasm_signature` has a default that does nothing.
4. A `Code` supertrait in `jaic-asm` holds `pos`, `label`, `bind`, `patch_frame(token, size)`, `resolve`, `clear` and `product`; both `Emit` traits extend it. `sub_rsp_patchable` returns a token and arm64's `sub_sp_patchable` emits two instructions. `Product::{Bytes, Text}` is what a finished function is. `Prec` is shared at the crate root. `CodeBuf` gained `mark`, `put_*`, `fixup`, `reloc` and `read_u32`.
5. `Text::new(names, unit)`: `names: &dyn Fn(SymId, &mut String)` writes a name into a buffer, and `unit` numbers the local labels so tasks never collide.
6. `TargetLower::code()` returns `&mut dyn Code` instead of `&mut CodeBuf`, because text emitters have no `CodeBuf`. `begin` is the prologue only; `func/calls.rs::bind_params` binds the incoming parameters afterwards. `TargetLower` gained `refuses_term` and `refuses_func` (a terminator and a signature can be refused too). `store_stack_arg`, `copy_bytes`, `load_piece` and `store_piece` are not there yet: part C1 adds them with stack arguments and aggregates, because nothing in the slice can call them.
7. `FuncCx::end_inst` takes the `Moves` (a result is stored to its home then). `FuncCx` carries the function's `SymId` (`sym()`) for `FrameDesc::func`. `FuncCx::new` takes the block labels. `Active` (in `func/alloc.rs`) is the allocator type; part R1 replaces it.
8. `Symbols::func` and `global` are `Vec<SymId>` lookups; internal functions and globals are one `local_symbols` run each, with names from a `NameTable` taken before the bodies are released. `Symbols::write_name` spells a symbol for the text emitters.
9. `emit_objects` takes `&mut Program` (as Cranelift's does) and, until the writers and encoders land, fails after the check with the missing part's name. `emit_text(program, options, path)` is new: the text path of the harness. `supports` is true for x86-64 Linux only.
10. `legalize_func` returns a `Cow<Func>`, not a function changed in place; `units::lower_unit` uses it that way.
11. `debug_writer` returns `Result<Box<dyn DebugWriter>, Error>`: `Err` names part D1 until it lands.
12. Tasks are runs of functions of about 2,000 IR instructions in function order (not largest first), and a call plan is made per call, not cached by signature; both are the integrator's to improve.
13. There is no section 8 in this file; the part table is in [direct-backend.md](direct-backend.md#part-table).

## 4. Measurement

Nothing here is a time. Counts come from cachegrind (`valgrind --tool=cachegrind`, I refs), `perf stat -e instructions:u` where allowed, and jaic's own counters.

**Compile speed.**

- Unit: **compiler instructions per IR instruction**: the inclusive instruction count of the backend's `emit_objects` under callgrind (`-serial_parse -threads 1`), which is how `compile-speed.md` splits Cranelift's cost today, divided by the instruction count of the `jaic-codegen-input` line. `jaic-codegen-stage` lines are seconds and are not used. The unit is comparable across programs and backends.
- Also per build: `jaic-alloc` blocks and bytes of the codegen stage, peak live heap (`-dev_alloc_stats`), object size, relocation records written.
- Workloads: `hello`, `gen-2k`, `gen-10k`, `gen-60k`, and the gate's upstream projects built natively in the `tools/bench` sandbox. Compared: `direct`, `cranelift`, `tpde` (Linux x86-64), `llvm` at `-O0`.
- Tooling: a `--codegen-instructions` mode for `tools/bench/main.py compile` that runs that callgrind measurement per backend (Phase 2 adds it); whole-build counts from `tools/bench/main.py compile --backends llvm,cranelift,tpde,direct --count-instructions --flags='-threads 1'` once `direct` is a `-backend` value (Phase 0), and native `direct` rows in `tools/bench/gate.py` with their own baseline entries (Phase 2), so a regression in the backend fails the gate.

**Output speed.** Instructions the built program retires, on `benchmarks/runtime/*.jai` and the corpus `*-run` workloads, same four backends; plus `.text` bytes.

**Targets to hold the work to** (calibrate in Phase 2, then put them in the gate):

| Measure | Target |
| --- | --- |
| Codegen instructions per IR instruction, no debug info | at most 400, and below TPDE's on Linux x86-64 (Cranelift is about 7,400) |
| With debug info | at most twice that |
| Codegen allocations | proportional to tasks, not functions: at most 1 block per function |
| Program instructions on `benchmarks/runtime` | at most Cranelift's on every program |
| `.text` size | at most 1.3 times LLVM `-O0` |
| Relocation records for calls between program functions | zero on ELF (default sections), COFF and Mach-O |

## 5. Correctness

**In isolation (Phase 1).** Each part is checked against something that is not our code:

| Part | Independent check |
| --- | --- |
| Encoders | Every form times a table of operand cases, assembled by `llvm-mc` into a checked-in fixture (`crates/jaic-asm/tests/fixtures/<isa>.txt`, written by a new `asm_fixtures.py` in `tools/generators`); the test compares bytes and needs no tool. A second, ignored-by-default test disassembles our bytes with `llvm-objdump` and compares text, over a randomized sweep. |
| Object writers | Write objects from scripted sink calls; read back with the `object` crate (dev-dependency) and compare sections, symbols and every relocation kind; compare with what the C driver assembles from the same calls through `AsmSink`; link a hand-made hello with the system linker where the host has it. |
| Unwind | `gimli`'s reader for `.eh_frame`; `llvm-readobj --unwind` and `llvm-objdump --unwind-info` text for the others. |
| DWARF, CodeView | `llvm-dwarfdump --verify` and the existing `debug_info` and `codeview` test expectations; `llvm-readobj --codeview`, `llvm-pdbutil`. |
| Conventions | Tables of signatures with locations worked out from the ABI documents, including each document's own examples. Their real test is Phase 2's C fixtures. |
| Allocator | A checker that replays the moves and operand registers the allocator chose over random functions on a made-up machine with 2 to 6 registers and asserts every use reads the value the IR names; the reference allocator as a second opinion. Also a fuzz target. |
| Lowering | Programs built through `Text` + `AsmSink` + the C driver and compared with the interpreter (`same_as_interp`), on the reference allocator. |

**End to end (Phase 2 and after).**

- `cargo nextest run -p jaic-cli --test native direct`: the corpus, compiler regressions, C ABI fixtures (`c-structs-by-value`, `c-aggregate-abi`, `c-variadic-aggregates`, `c-struct-returns`, `c-long-double`, callbacks), fibers and examples, as for the other backends.
- `tools/differential/jaic_sweep.py --backend direct corpus regressions examples upstream` (`upstream` only inside the `tools/bench` sandbox).
- `tools/differential/jaic_diff.py` gains a `native-direct` backend: every program's exit status and output must equal the interpreter's and LLVM's. Sets: `corpus`, `stdlib`, `regressions`, and `gen:SEED:COUNT` from `jaigen.py`.
- `jacket test -q` with `direct` as the backend, for the stdlib.
- `--test debug_info direct`: `llvm-dwarfdump --verify`, gdb and lldb breakpoints, stepping and locals; `--test visualizers` on Windows.
- Determinism: `tools/differential/determinism.py` with `-backend direct` at several `-threads`.

**Fuzzing**, added where the consolidated `tools/fuzz` layout puts targets (today the cargo-fuzz targets are in `fuzz/` with `fuzz/targets.json`): `direct_alloc` (the allocator checker on arbitrary input), `direct_object` (random sink calls, read back), `direct_encode` (random forms against the fixture decoder), and a program-level target that feeds `generated` programs to `same_as_interp`. Nightly `jaic_diff.py gen:` runs include `native-direct`.

**Refusals.** `tpde_refuses_what_it_cannot_build` has a `direct` twin: each refused construct fails before an object is written and names the construct.

## 6. Stages and exit criteria

Each stage lands green on main. While `direct` is by-name only, a build it cannot write fails; nothing falls back.

**Phase 0: interfaces (one session).** The crates, every trait and type of section 3, the driver, analysis, frame, symbols, data, shared call lowering, the reference allocator, scalar-only conventions, the `Text` emitters, `AsmSink`, the harness, `-backend direct` and `Build_Backend.DIRECT`, and one thin vertical slice on x86-64 Linux (constants, integer arithmetic, loads and stores of slots, direct calls, `Ret`, `Jump`, `Branch`) through `Via::TextAsm`.
Exit: hand-built `ir::Program`s for each slice instruction run and match the interpreter; every Phase 1 brief's files exist with their module declarations, so parts edit only their own files; `cargo clippy --all-targets -- -D warnings` and the existing suites pass; `-backend direct` on a real program fails with the name of the first instruction it lacks.

**Phase 1: parts (parallel sessions).** Section 8 lists them with sizes. Each exits on its own isolation tests. None needs another to be finished.

**Phase 2: integration (one session), cheapest target first.**

1. *x86-64 Linux.* Real allocator, encoder, ELF writer, `.eh_frame`, System V, line tables. Exit: the `native direct` suite, the sweep (`corpus regressions examples`) and `jaic_diff` with `native-direct` pass with the same pass and fail sets as Cranelift; the measurement table is filled in and the compile-speed targets are met or the gap is explained by a profile.
2. *arm64 Linux* under qemu. Same exit.
3. *wasm32 and wasm64* under node's WASI. Exit: `jaic_diff --backends interp,wasm-native` with `direct` writing the module agrees on `corpus` and `regressions`.
4. *macOS x86-64 and arm64, Windows x86-64 and arm64.* Built and read back in the container; the orchestrator runs the suites on the Mac and Windows machines and reports failures back. Exit: the same suites pass on CI's macOS and Windows legs.
5. Native `direct` rows in the perf gate.

**Stage D: debug-info parity.** Variables, scopes, globals and types in DWARF and CodeView (the writers already describe them; this stage is homes for variables whose address is not a slot, scope ranges, Mach-O address patching inside the writer, natvis). Exit: `--test debug_info direct` and `--test visualizers` pass with the expectations Cranelift's builds meet; gdb, lldb and cdb step line by line and print locals on each host; `llvm-dwarfdump --verify` is clean.

**Stage E: light optimizer** (`opt/`, on for a new level or by flag; decision 6). In order of value per line: promote slots whose address is never taken to values (the analysis `interp/code/promote.rs` has), with cross-block allocation for them; constant folding and dead-definition removal during the analysis pass; branch threading over blocks that only jump; strength reduction of multiply and divide by constants; inlining of `inline` procedures under a size bound. Exit: program instructions on `benchmarks/runtime` at most LLVM `-O0`'s on every program and at most 0.6 of unoptimized `direct` on the geometric mean; compile cost at most 1.5 times unoptimized `direct`; `jaic_diff` clean with the optimizer on.

**Stage F: defaults and removal** (decision 7).

## 7. Risks and decisions

Each with a recommendation.

1. **Name.** `-backend direct`, `Build_Backend.DIRECT`, crate `jaic-direct`. Recommend it or pick another before Phase 0; renaming later touches every brief.
2. **The queued object-writer brief.** It and this plan both create `jaic-object`. Recommend: hold it; Phase 0 defines the sink; its ELF, COFF and Mach-O steps are parts O1 to O3 here; its "replace `ObjectModule` in Cranelift" step becomes a follow-up that only makes sense if Cranelift stays (decision 7).
3. **Our own linker.** After this lands, linking is the largest stage of small debug builds. Recommend no for now: it is a project of the same size again per format, and the resolved-in-writer calls already cut the linker's input. Revisit with measurements after Phase 2.
4. **Jai calling convention.** Recommend the platform C convention for Jai procedures, as all three backends do today (results beyond two per class through a hidden pointer). Debuggers, unwinders and profilers then need nothing special. A tuned convention (context in a reserved register, more result registers) is an optimizer-stage question.
5. **DWARF through gimli.** Recommend keeping `jaic-dwarf` unchanged. It is format-neutral already and its cost is measured (two units encoded at a time). Replace gimli's writer with a streaming one only if Phase 2's memory numbers put it on top.
6. **Optimizer and debugging.** A promoted variable is no longer at a fixed address, so it needs location lists and is not always inspectable. Recommend: unoptimized `direct` never promotes a named variable; the optimizer runs at a level of its own between `-O0` and LLVM's, and never by default in debug builds.
7. **When it becomes the default, and what goes.** Recommend: (a) `AUTO` picks `direct` for unoptimized builds per target once that target passes Phase 2's exit and one release has shipped it by name, with LLVM as the fallback for refusals, as Cranelift has today; (b) remove TPDE as soon as `direct` beats it on Linux x86-64, which also removes the C++ build (cmake, clang, vendored sources); (c) remove Cranelift after all six native targets and stage D, which also removes `cranelift-*`, `object` write and the need for the object-writer follow-up.
8. **Tools in tests.** Fixtures are checked in, so default tests need no assembler. The `TextAsm` harness path needs the C driver (already needed by the native tests), `llvm-mc`/`llvm-objdump` only to regenerate fixtures, qemu for arm64 Linux, node 24 for wasm. A missing tool fails with its install hint.
9. **Targets no session can run.** macOS and Windows parts are written against read-back tests and verified on the Mac and Windows machines. Expect the boundary bugs there (Mach-O debug addresses, COFF `__imp_`, arm64 Windows unwind), and budget Phase 2's step 4 for them.
10. **New ground.** Arm64 Windows and wasm have no unoptimized backend today except LLVM, so there is no second opinion but LLVM `-O0` and the interpreter.
11. **Wasm is a second code generator.** It shares the frame of the backend, not the lowering. If scope must shrink, it is the part to defer: wasm builds keep LLVM.
12. **Many sessions in one crate.** Phase 0 creates every file and `mod` line; a part owns its files and may not edit another's or the interfaces. An interface that turns out wrong is reported, not patched locally; the integrator changes it once.
13. **Bounded gain.** If the front end stays where it is, an unoptimized build gets at most as much faster as codegen's share of it. The module cache multiplies the value of this work (cached front end leaves codegen and link), so the two are worth sequencing together.
14. **Fixed frame shape.** Only caller-saved registers, a frame pointer always. Costs some code quality; buys one prologue, one unwind template per format, and variables that are always inspectable. Recommend keeping it for the unoptimized tier.
15. **Clean writing.** Encoders and writers are written from the vendor manuals, the psABI documents and the format specifications, not copied from Cranelift, TPDE or LLVM.

