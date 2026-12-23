//! LLVM backend for the jaic compiler core.
//!
//! [`emit_object`] lowers an `ir::Program` to LLVM IR and writes a native
//! object file ([`emit_objects`] splits large unoptimized builds across threads). Linking, the
//! build options and the loader for this backend as a library live in `jaic-native`, which this
//! crate re-exports so a caller that links LLVM directly needs only this one.
//!
//! `jaic-llvm` translates the `jaic::ir::Program` into LLVM IR and writes object files; `jaic-native` links them with the system `cc`. A release `jaic` opens this crate as the `libjaic_backend` library (`jaic-backend`) on the first native build. Optimized builds use it, and so do unoptimized ones with `-backend llvm` or that Cranelift cannot write; `-interp` uses the interpreter and `-check` only type-checks.
//!
//! ## Emitting an object file
//!
//! `emit_object` in `lib.rs`:
//!
//! 1. Builds a target machine for the host or `Options::target`. The CPU is the oldest one the triple runs on (`baseline_cpu`), not the build machine's, because release archives are built on one runner and run on others. `Build_Options.llvm_options.target_system_cpu`/`target_system_features` override it; `"native"` targets the build machine.
//! 2. `lower::lower_program` declares every function, foreign symbol and global, fills initialisers, then defines bodies.
//! 3. The module is verified (debug builds or `-dev_verify_ir`), optionally optimised with `default<On>`, and written out.
//!
//! At `-O0` the target machine uses `FastISel` instead of `GlobalISel`, which is the default for unoptimized `AArch64` code (`llvm_c::use_fast_isel`).
//!
//! ### Codegen units
//!
//! `emit_objects` splits a large program into units, one LLVM context and module per thread.
//!
//! - Count: one for sanitized builds, wasm, `-emit_ir` and `output_*` options. Otherwise `-codegen_units`, else one per 5,000 IR instructions (20,000 optimised), at most 8 for optimised builds and 24 for unoptimised ones. The number of threads doesn't change it, so a program builds to the same bytes on every machine. A huge unoptimised program gets more units (up to 64) so modules are freed as they finish and peak memory stays low.
//! - Unoptimised: functions go largest first to the least loaded unit. Optimised: divided by call graph (below).
//! - An optimised build also gets a module of code that runs only on failure, built without optimization (below).
//! - Each module defines its own functions and declares what it uses. A lookup by name (`libc_call`, `llvm.*`) must call `declare_named` first or LLVM renames the later symbol and the link fails. Internal symbols another unit uses become hidden external; use `Backend::internal_linkage` for new ones.
//! - Objects are `path`, `path.1.o`, ...; the CLI links and deletes them. `-o x.o` stays one module.
//!
//! **Dividing before the optimizer** (`partition.rs`). The optimizer is most of an `-O2` build and serial for one module, so a program of two or more units is divided first and each part runs the whole pipeline on its own thread.
//!
//! - A function or global with exactly one referrer hangs under it, and the forest is cut where a group exceeds its share. Most callers stay in their module, so single-caller inlining and constant propagation still work.
//! - A small function of another module (at most 200 IR instructions, plus a budget of 12% of the module) is copied as `available_externally` for inlining. `inline` functions are copied everywhere. Small read-only globals are copied too.
//! - `inline_cuts` stops one driver function (`main`, a test runner) from absorbing the program: past `INLINE_CAP` (4,000 estimated instructions) its largest inlinable callees are marked `noinline`.
//!
//! **Dividing by source folder** (`module_units.rs`, `-module_units`). For building again after an edit: a unit is a folder, not a size, so an edit leaves most units as they were. A function whose callers are all in one other unit joins it, and a function of at most 100 IR instructions (`COPY_MAX`, halved for each copy it is reached through) is copied into the units that call it. The names of the functions do not hold where in a file they are written (`Options::names_without_positions`). A build with more than one folder may run about 1% more instructions than one module. Not for `-codegen_units`, sanitizers, wasm or `output_*` options.
//!
//! - With `-cache` the objects are kept (`object_cache.rs` lists what their key holds and why nothing else matters). Each unit is optimized from its bitcode read back, with or without a cache, so both give the same bytes. `-verbose` prints how many objects were kept and made.
//! - A line added to a file moves the line numbers of what follows it in checks and debug information, so it makes the units that hold that code again; an edit within a line does not.
//! - `COPY_MAX` is a balance: 50 loses the inlining of `Byte_Search.find` into the regex loop of `examples/seek`, and 200 lets a line added to `Basic` make over a quarter of the units again.
//!
//! **Dead and cold code** (`partition::classify`). Code reached from the entry points (`main`, `#program_export`s and the check reporter) is live; the rest (procedures only compile-time code ran) is not lowered at all. Live code reached only through a procedure with the `@Cold` note, or through the check reporter every failed check calls, is cold. Cold code goes to a module of its own, written at `-O0` (no passes, `FastISel`) while the others run the pipeline; calls into it are never inlined, and the `@Cold` procedures and the check reporter are marked `cold` so the optimizer moves the calling branches out of line. A program with less than `COLD_MIN` (2,000) cold instructions keeps them in the optimised modules. This applies when the build would be split anyway: not for `-codegen_units 1`, sanitizers, IR output or wasm.
//!
//! **Splitting after the optimizer** (`split.rs`). A program too small to divide is optimised as one module, then machine code generation runs in parallel (one unit per 3,500 LLVM instructions, `INSTS_PER_UNIT`, at most 8, `MAX_UNITS`). The code is the same whatever the count. `strip_body` must delete whole blocks, not instructions one at a time, or debug records land on the wrong function and LLVM crashes.
//!
//! ### Lowering rules (`lower.rs`)
//!
//! - Every function has `"frame-pointer"="non-leaf"` so frame-pointer stack walks see jaic frames.
//! - On `AArch64` a Jai-convention function returning one `i8` or `i16` gets `zeroext` on the result (`lower_sig`). `FastISel` sends a function with a bare narrow result to the slow instruction selector; C-convention results stay as they are, because a C callee need not extend and the attribute would let the caller assume it did.
//! - Each IR `Val` is an SSA value; blocks are emitted so the likely successor falls through, and check failure blocks go to the end. A block whose only entry is a `Jump` is emitted inside the block of that jump: fewer blocks cost every later pass less. `Slot`s are allocas in the first block. Pointers are opaque.
//! - Integer semantics match the interpreter: division by zero traps, `INT_MIN / -1` wraps, shifts of `>= bits` give 0, float-to-int saturates.
//! - Globals are packed structs of byte runs and relocations. Every foreign call is an indirect call typed from its `Sig`.
//! - Unoptimised code inlines small copies and skips guards for constant divisors. Null checks (`ir::NullChecks`, shared with the other native backends) are skipped for an address that cannot be null (a slot, global or function, or a field of one), for a pointer an access already went through in the same block or in a block that dominates this one, and for a pointer loaded from a local variable that is known to hold one. An access at a field offset vouches for the same and larger offsets only. What each local that is only loaded and stored directly holds at the start of a block is the meet over the blocks that lead to it, found once per function, so a pointer checked before a branch, a join or a loop is not checked again inside or after it, unless some path stores another pointer to its variable. A new instruction that writes a slot, changes a pointer or lets a slot address escape must update `NullChecks::step` and the backends' calls to it.
//! - `Conv::C` signatures use the real C convention for aggregates (`jaic::abi`).
//! - Pointer facts come from the frontend, never from guessing:
//!   - A parameter in `Func::trusted` (the context, incoming aggregates) gets `nonnull`. Its index is mapped through the ABI plan (`lower/symbols.rs`), because a C aggregate may become several registers or disappear. User pointer parameters stay plain: Jai pointers may be null, and a Jai aggregate parameter may alias another argument, so there is no `noalias`.
//!   - A `PtrAdd` gets `inbounds` only when `ir::Builder` proved it stays inside a live stack allocation: an offset into a slot that fits, or an element address after a fixed-array bounds check. Loads, casts and raw pointer arithmetic drop the proof.
//!   - Adding a fact LLVM can rely on turns a wrong fact into undefined behaviour. Keep each one backed by a frontend guarantee and an IR test (`llvm_pointer_facts.rs`, `llvm_inbounds.rs`).
//!
//! ### Attributes the backend does not emit
//!
//! The backend emits no `noalias`, `noundef` or `unnamed_addr`, and runs no whole-program `FunctionAttrs` pass, because the IR does not prove what each one promises:
//!
//! - `noalias` on return storage: `lower::control::call` takes the output pointer from `args[sig.out_index()]`, including C `sret`; it does not allocate it.
//! - `noalias` on aggregate parameters: Jai aggregates arrive as pointers and may alias another argument (`llvm_pointer_facts.rs` mutates through one). C `Passing::Indirect` copies into `call_temp`, which is call-site storage only; pointers inside the copied value can still alias.
//! - `noundef` on scalars: `call_temp` rounds aggregate scratch up to 16 bytes, and register marshalling copies only the aggregate's size, so padding bytes can reach a scalar. Foreign results and uninitialized values are not proven either.
//! - `unnamed_addr` on constants: `lower/symbols.rs` maps `Global::read_only` to `constant`, but the address of read-only storage can still be observed (strings, exported globals, relocations).
//! - `FunctionAttrs` over the whole program: `emit_module` lowers each planned shard and runs its pipeline there, so no LLVM module holds the whole program before `partition.rs`.
//!
//! An attribute LLVM can rely on turns a wrong fact into undefined behaviour, so a new one needs a frontend guarantee and an IR test.
//!
//! ### SIMD lowering (`simd/`)
//!
//! Turns `ByteLookup` and `SignMask` (intrinsics) into the best instruction the target has, with the same result everywhere. `x86.rs` uses `pshufb` (SSSE3/AVX2/AVX-512BW), `aarch64.rs` uses NEON `tbl1`, `wasm.rs` swizzle, and `generic.rs` is the fallback and reference. Each dispatch tries backends in order; a backend returns `Ok(false)` if it does not apply. `Target::resolve` reads the real CPU name and feature string, so `+x`/`-x` features work. There is no SVE backend.
//!
//! An `inline` procedure is lowered on its own, before LLVM inlines it, so `jaic::ir::add_feature_copies` first gives each `#target_features` caller a copy with its features; without it `lookup` would get the build's instructions everywhere.
//!
//! `X86Sha` (the x86 SHA instructions of `#asm` and `Extensions/SIMD`) goes to `x86::sha` with the function's own target (an `#asm SHA` block whose procedure lacks the feature gets inline assembly instead): `Target::extended` applies the procedure's `#target_features` to the machine's, so a procedure with `sha` gets `llvm.x86.sha*` and any other gets `0`, which makes the caller compute the result. `ArmSha` (`aarch64.rs`, `llvm.aarch64.crypto.*`) needs the `sha2` or `sha3` feature.
//!
//! `StringCompare` (the SSE4.2 string compares of `#asm`) lowers to a call to `jaic.string_compare.<ctl>.<i|e>`, an internal helper made once per module and control byte from lane-wide vector compares. `ir::string_compare` is the reference both the helper and the interpreter follow. It stays a call: expanded at each use, the element compares would make very long blocks.
//!
//! ## Changing the backend
//!
//! - New IR instruction or intrinsic: `Backend::inst`/`Backend::intrinsic` in `lower.rs`, with semantics identical to `interp/mod.rs`.
//! - New architecture: an `Arch` variant and classification in `abi.rs`, plus inline-asm intrinsics in `lower.rs`.
//! - New instruction set: `Feature` variants and `cpu_features` in `simd/features.rs` with a test, then the path in the architecture file guarded by `cx.target.has(..)`, more specific first.
//! - New SIMD intrinsic: the `ir::Intrinsic` variant with sema and interpreter parts, then `generic::<name>`, a dispatch function and a call in `lower.rs`. A mistyped LLVM intrinsic fails at lowering, but one the target cannot select fails only in codegen: check with `-emit_ir` and build an object.
//! - Debug info is in `debuginfo.rs`; `lower.rs` only calls its hooks.
//! - To make a library procedure cold, give it `@Cold` after its body; the note sets `Func::cold`, read by `partition::classify`. Only mark code that runs on failure and ends the program or is otherwise never in a loop.
//! - Module-level things (a global, a constructor list) are emitted once in unit 0. A new way for lowered code to refer to another function or global must be added to `partition::references`.
//! - Testing units: CI runs `JACKET_TEST_CODEGEN_UNITS=4 cargo nextest run -p jaic-cli --test native --test optimized_split --test debug_info --test embedded_data`. With several units `-emit_ir` writes `x.n.ll` per unit; tests reading IR must read every part (`read_ir_parts`) or pin `-codegen_units 1`. `-dev_split_units 4` forces the post-optimizer split.
//! - On Windows `#program_export` is `dllexport`; on WebAssembly foreign procedures become imports.
//!
//! ## Options and constants
//!
//! - `-dev_verify_ir`, `-codegen_units N` (`-no_split` is 1, for whole-program optimisation), `-dev_split_units N`, `-module_units`, `[experimental] codegen_units` in `jacket.toml`.
//! - Constants: `INSTS_PER_UNIT`, `UNOPT_UNITS`, `OPT_INSTS_PER_UNIT`, `MAX_OPT_UNITS`, `COLD_MIN` (`emit.rs`), `INSTS_PER_UNIT`, `MAX_UNITS` (`split.rs`), `IMPORT_MAX`, `IMPORT_BUDGET_PERCENT`, `INLINE_CAP`, `INLINE_SMALL` (`partition.rs`), `COPY_MAX`, `COPY_DEPTH` (`module_units.rs`).
//! - `-O0..-O3`, `-emit_ir file.ll`, `-no_debug_info`, `-sanitize`, `-os`, `-target triple`.
//! - Building needs `llvm-sys` (or `LLVM_PREFIX`) pointing at the pinned LLVM.
//!
//! ## Building and testing
//!
//! `inkwell`, the system `cc` for linking, `jaic` for the IR and `jaic::abi::Arch`. SIMD tests: `cargo nextest run -p jaic-llvm simd`.
mod debuginfo;
mod emit;
mod llvm_c;
mod lower;
mod machine;
mod module_units;
mod object_cache;
mod partition;
mod simd;
mod split;

pub use jaic_native::{
    Codegen, LinkInputs, LinkRequest, ObjectCache, OptLevel, Options, SANCOV_PASS, Sanitize,
    WasmLink, archive, check_sanitizer_target, fix_malloc_zone_for_fork, link, link_failure,
    link_inputs, link_wasm, linker_not_run, used_libraries, write_dsym,
};

pub use self::emit::{emit_object, emit_object_with, emit_objects, emit_objects_with};

/// The version of the LLVM this crate links, for the build's `Backend` line (`23.1.0`).
pub const VERSION: &str = env!("JAIC_LLVM_VERSION");

#[cfg(test)]
mod tests {
    use std::path::Path;

    use inkwell::attributes::{Attribute, AttributeLoc};
    use inkwell::context::Context;
    use inkwell::targets::TargetMachine;
    use jaic::target::Target as BuildTarget;

    use super::*;
    use crate::emit::{apply_abi_unwind_attributes, apply_codegen_attributes, unit_path};
    use crate::machine::{baseline_cpu, cpu_and_features, target_machine};

    #[test]
    fn windows_frame_functions_keep_async_unwind_tables_even_when_nounwind() {
        for triple in [
            "x86_64-pc-windows-msvc",
            "x86_64-pc-windows-gnu",
            "aarch64-pc-windows-msvc",
            "aarch64-unknown-linux-gnu",
            "arm64-apple-macosx11.0",
        ] {
            let target = BuildTarget::parse(triple).unwrap();
            let context = Context::create();
            let module = context.create_module("native_unwind_contract");
            let function = module.add_function(
                "frame_function",
                context.void_type().fn_type(&[], false),
                None,
            );
            let declaration = module.add_function(
                "foreign_declaration",
                context.void_type().fn_type(&[], false),
                None,
            );
            let block = context.append_basic_block(function, "entry");
            let builder = context.create_builder();

            builder.position_at_end(block);
            builder.build_return(None).unwrap();
            function.add_attribute(
                AttributeLoc::Function,
                context.create_enum_attribute(Attribute::get_named_enum_kind_id("nounwind"), 0),
            );
            apply_abi_unwind_attributes(&context, &module, target.arch().unwrap()).unwrap();
            apply_codegen_attributes(&context, &module, &Codegen::default(), target);
            let kind = Attribute::get_named_enum_kind_id("uwtable");
            let actual = function
                .get_enum_attribute(AttributeLoc::Function, kind)
                .map(inkwell::attributes::Attribute::get_enum_value);

            assert_eq!(actual, target.is_windows().then_some(2), "target {target}");
            assert!(
                declaration
                    .get_enum_attribute(AttributeLoc::Function, kind)
                    .is_none()
            );
        }
    }

    #[test]
    fn other_units_write_their_own_ir_files() {
        let path = Path::new("out/prog.ll");

        assert_eq!(unit_path(path, 0), path);
        assert_eq!(unit_path(path, 2), Path::new("out/prog.2.ll"));
        assert_eq!(unit_path(Path::new("prog"), 1), Path::new("prog.1"));
        assert_eq!(
            unit_path(Path::new("a.unoptimized.bc"), 3),
            Path::new("a.unoptimized.3.bc")
        );
    }

    #[test]
    fn builds_target_the_baseline_cpu_not_the_build_machine() {
        let target = |triple: &str| BuildTarget::parse(triple).unwrap();
        let linux = target("x86_64-unknown-linux-gnu");

        assert_eq!(
            cpu_and_features(None, None, linux),
            ("x86-64".into(), String::new())
        );
        assert_eq!(cpu_and_features(Some(""), None, linux).0, "x86-64");
        assert_eq!(
            cpu_and_features(None, None, target("arm64-apple-macosx11.0")).0,
            "apple-m1"
        );
        assert_eq!(
            cpu_and_features(None, None, target("aarch64-unknown-linux-gnu")).0,
            "generic"
        );
        assert_eq!(
            cpu_and_features(Some("skylake"), Some("+avx2"), linux),
            ("skylake".into(), "+avx2".into())
        );
        assert_eq!(
            cpu_and_features(None, Some("+simd128"), target("wasm64-unknown-wasi")),
            ("generic".into(), "+simd128,+bulk-memory".into())
        );
        // Bare metal runs with the MMU off, where unaligned accesses fault: strict alignment, unless
        // the build says otherwise.
        let none = target("aarch64-none-elf");

        assert_eq!(
            cpu_and_features(None, None, none),
            ("generic".into(), "+strict-align".into())
        );
        assert_eq!(
            cpu_and_features(None, Some("-strict-align"), none).1,
            "-strict-align"
        );
        let (native, features) = cpu_and_features(Some("native"), None, linux);

        assert_eq!(native, TargetMachine::get_host_cpu_name().to_string());
        assert_eq!(features, TargetMachine::get_host_cpu_features().to_string());
        // A host build (no `-target`) gets the baseline too.
        let (machine, _, target, _) = target_machine(&Options::default()).unwrap();

        assert_eq!(machine.get_cpu().to_string_lossy(), baseline_cpu(target));
    }
}
