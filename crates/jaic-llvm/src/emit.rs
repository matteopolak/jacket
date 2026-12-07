//! Emitting objects and IR for a program, split into codegen units.
use std::path::{Path, PathBuf};

use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::context::Context;
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::FileType;
use jaic::ir::{self, Program};
use jaic::target::Target as BuildTarget;
use jaic_native::check_sanitizer_target;
use jaic_native::stages::{self, Stage};
use jaic_native::{Codegen, ObjectWriter, OptLevel, Options};

use super::lower::Shard;
use super::machine::{set_coverage_options, target_machine, verify_ir};
use super::partition::func_weight;
use super::{debuginfo, green, lower, partition, simd, split, tpde};

/// Lower `program` (or one shard of it) to one LLVM module and write it as an object file.
/// With `split_after_opt`, an optimized module large enough is written as several objects
/// in parallel (`split.rs`); the objects written are returned. The time each step takes goes to
/// its [`Stage`]; what no other stage claims (setting up and tearing down the module, verifying,
/// writing IR) is [`Stage::Unit`].
fn emit_module(
    program: &Program,
    options: &Options,
    path: &Path,
    shard: Option<Shard>,
    split_after_opt: bool,
    leak: bool,
    no_inline: &[bool],
) -> Result<Vec<PathBuf>, String> {
    // Without +atomics LLVM may lower atomic IR to ordinary wasm accesses.
    // Select the required target feature from the program, not a module name or
    // fixture. An explicit contradictory feature is a configuration error.
    let atomic_options;
    let options = if options.target.is_some_and(jaic::target::Target::is_wasm)
        && program.funcs.iter().flatten().flat_map(|f| &f.blocks).flat_map(|b| &b.insts).any(|i| {
            matches!(i, ir::Inst::Intrinsic(call) if matches!(call.op,
                ir::Intrinsic::CompareAndSwap | ir::Intrinsic::AtomicLoad(_) |
                ir::Intrinsic::AtomicStore(_) | ir::Intrinsic::AtomicRmw(..) | ir::Intrinsic::AtomicCas(..)))
        }) {
        let mut selected = options.clone();
        let features = selected.features.get_or_insert_default();

        if features.split(',').rev().find(|f| matches!(f.trim(), "+atomics" | "-atomics"))
            .is_some_and(|f| f.trim() == "-atomics") {
            return Err("atomic operations require the WebAssembly atomics target feature".into());
        }

        if !features.is_empty() { features.push(','); }
        features.push_str("+atomics");
        atomic_options = selected;
        &atomic_options
    } else { options };

    if options.sanitize.any() {
        check_sanitizer_target(options.target)?;
    }

    let started = std::time::Instant::now();
    let (machine, triple, build_target, arch) = target_machine(options)?;
    let tpde = options.codegen.writer == ObjectWriter::Tpde;

    if tpde {
        tpde::check(options, build_target)?;
    }

    let context = Context::create();

    if !wants_ir_text(options) {
        discard_value_names(&context);
    }

    let module = context.create_module("jai");

    module.set_triple(&triple);
    module.set_data_layout(&machine.get_target_data().get_data_layout());
    // TPDE writes no debug information, so the module carries none.
    let debug = (options.debug_info && !tpde).then(|| {
        (
            debuginfo::DebugFormat::for_target(build_target),
            options.opt_level != OptLevel::O0,
        )
    });

    // Time claimed by the other stages; the rest of the unit's time is `Stage::Unit`.
    let mut claimed = std::time::Duration::ZERO;

    macro_rules! claim {
        ($stage:expr, $work:expr) => {{
            let at = std::time::Instant::now();
            let result = stages::time($stage, || $work);

            claimed += at.elapsed();
            result
        }};
    }

    claim!(Stage::Lower, {
        lower::lower_program(
            &context,
            &module,
            program,
            &lower::LowerOptions {
                arch,
                target: build_target,
                shard,
                debug,
                unoptimized: options.opt_level == OptLevel::O0,
                no_inline,
                simd: simd::Target::resolve(
                    arch,
                    &machine.get_cpu().to_string_lossy(),
                    &machine.get_feature_string().to_string_lossy(),
                ),
                features: &machine.get_feature_string().to_string_lossy(),
                writer: options.codegen.writer,
            },
        )?;
        apply_abi_unwind_attributes(&context, &module, arch)
    })?;
    let unit = shard.map_or(0, |s| s.index);

    if let Some(ir_path) = &options.emit_ir {
        module
            .print_to_file(unit_path(ir_path, unit))
            .map_err(|e| e.to_string())?;
    }

    if verify_ir(options) {
        module
            .verify()
            .map_err(|e| format!("invalid LLVM IR: {e}"))?;
    }

    apply_codegen_attributes(&context, &module, &options.codegen, build_target);

    for name in options.opt_level.size_attributes() {
        let kind = Attribute::get_named_enum_kind_id(name);

        for function in module.get_functions() {
            if function.count_basic_blocks() > 0 {
                function.add_attribute(
                    AttributeLoc::Function,
                    context.create_enum_attribute(kind, 0),
                );
            }
        }
    }

    if let Some(path) = &options.codegen.bitcode_before
        && !module.write_bitcode_to_path(unit_path(path, unit))
    {
        return Err(format!("could not write `{}`", path.display()));
    }

    if options.sanitize.address {
        // ASan instruments only functions with this attribute (Clang adds it to each
        // definition it emits); declarations are left alone.
        let kind = Attribute::get_named_enum_kind_id("sanitize_address");

        for function in module.get_functions() {
            if function.count_basic_blocks() > 0 {
                function.add_attribute(
                    AttributeLoc::Function,
                    context.create_enum_attribute(kind, 0),
                );
            }
        }
    }

    if options.sanitize.coverage || options.sanitize.fuzzer {
        set_coverage_options(options.sanitize.fuzzer);
    }

    let mut passes: Vec<&str> = options.opt_level.pipeline().into_iter().collect();

    passes.extend(options.sanitize.passes(options.opt_level));

    if options.opt_level == OptLevel::O0
        && let Some(p) = &options.codegen.o0_passes
    {
        passes.push(p);
    }

    if !passes.is_empty() {
        let pass_options = PassBuilderOptions::create();
        let c = &options.codegen;

        if let Some(on) = c.loop_unrolling {
            pass_options.set_loop_unrolling(on);
        }

        if let Some(on) = c.loop_vectorization {
            pass_options.set_loop_vectorization(on);
            pass_options.set_loop_interleaving(on);
        }

        if let Some(on) = c.slp_vectorization {
            pass_options.set_loop_slp_vectorization(on);
        }

        if let Some(on) = c.merge_functions {
            pass_options.set_merge_functions(on);
        }

        claim!(
            Stage::Optimize,
            module
                .run_passes(&passes.join(","), &machine, pass_options)
                .map_err(|e| e.to_string())
        )?;
    }

    // Instrumentation/optimization can introduce definitions. They have the same ABI
    // obligations as source functions, including when a pass ignores synthesis defaults.
    apply_abi_unwind_attributes(&context, &module, arch)?;

    if let Some(path) = &options.codegen.ir_after {
        module
            .print_to_file(unit_path(path, unit))
            .map_err(|e| e.to_string())?;
    }

    if let Some(path) = &options.codegen.bitcode_after
        && !module.write_bitcode_to_path(unit_path(path, unit))
    {
        return Err(format!("could not write `{}`", path.display()));
    }

    if split_after_opt && !options.sanitize.any() {
        let units = split::units_for(&module, options.codegen.split_units);

        if units > 1 {
            let make = || target_machine(options).map(|(machine, ..)| machine);
            let fibers = jaic::fiber::module_asm(arch, build_target.is_apple());

            let written = claim!(
                Stage::Emit,
                split::emit(
                    &module,
                    units,
                    path,
                    build_target.is_windows(),
                    fibers.as_deref(),
                    &make,
                )
            );

            stages::record(
                Stage::Unit,
                started,
                started.elapsed().saturating_sub(claimed),
            );

            return written;
        }
    }

    claim!(
        Stage::Emit,
        if tpde {
            tpde::write(&module, path)
        } else {
            machine
                .write_to_file(&module, FileType::Object, path)
                .map_err(|e| e.to_string())
        }
    )?;

    if leak {
        // The process links and exits next: tearing down a large module takes about as long as
        // writing its object (`docs/compiler/compile-speed.md`).
        std::mem::forget(module);
        std::mem::forget(context);
        std::mem::forget(machine);
    } else {
        drop(module);
        drop(context);
        drop(machine);
    }

    stages::record(
        Stage::Unit,
        started,
        started.elapsed().saturating_sub(claimed),
    );
    Ok(vec![path.to_path_buf()])
}

/// Where codegen unit `unit` writes its copy of an IR or bitcode output: the path itself for the
/// first unit, `x.1.ll`, `x.2.ll`... for the others. Units are normally one when IR is asked for;
/// `-codegen_units` can force several, and each then keeps its own file instead of the units
/// overwriting one another.
pub(super) fn unit_path(path: &Path, unit: u32) -> PathBuf {
    if unit == 0 {
        return path.to_path_buf();
    }

    let mut name = path.file_stem().unwrap_or_default().to_os_string();

    name.push(format!(".{unit}"));

    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }

    path.with_file_name(name)
}

/// Whether the caller reads the LLVM IR text (`-emit_ir`, `output_llvm_ir`, bitcode), which is
/// easier to follow with the value and block names lowering gives.
fn wants_ir_text(options: &Options) -> bool {
    let c = &options.codegen;

    options.emit_ir.is_some()
        || c.ir_after.is_some()
        || c.bitcode_after.is_some()
        || c.bitcode_before.is_some()
}

/// Do not keep names on instructions, arguments and blocks: nothing reads them, and at `-O0`
/// uniquing and storing them was a visible share of lowering.
#[allow(unsafe_code)]
fn discard_value_names(context: &Context) {
    // SAFETY: `context` is live; the setting only affects values created afterwards.
    unsafe {
        inkwell::llvm_sys::core::LLVMContextSetDiscardValueNames(
            inkwell::context::AsContextRef::as_ctx_ref(&context),
            1,
        );
    };
}

/// Windows stack walks and asynchronous exceptions need tables even for inferred `nounwind`
/// functions. Frame pointers and language exception propagation are independent of this ABI.
pub(super) fn apply_abi_unwind_attributes<'ctx>(
    context: &'ctx Context,
    module: &inkwell::module::Module<'ctx>,
    arch: jaic::abi::Arch,
) -> Result<(), String> {
    if !arch.is_windows() {
        return Ok(());
    }

    // LLVM UWTableKind::Async = 2 (llvm/Support/CodeGen.h). A module default also
    // covers functions synthesized by instrumentation and outlining passes.
    if module.get_flag("uwtable").is_none() {
        // LLVM’s C API exposes no Max flag behavior; construct its documented
        // metadata record directly (LangRef: Module Flags Metadata, behavior 7).
        let flag = context.metadata_node(&[
            context.i32_type().const_int(7, false).into(),
            context.metadata_string("uwtable").into(),
            context.i32_type().const_int(2, false).into(),
        ]);

        module
            .add_global_metadata("llvm.module.flags", &flag)
            .map_err(|error| error.to_string())?;
    }

    let kind = Attribute::get_named_enum_kind_id("uwtable");

    for function in module.get_functions() {
        if function.count_basic_blocks() > 0 {
            function.add_attribute(
                AttributeLoc::Function,
                context.create_enum_attribute(kind, 2),
            );
        }
    }

    Ok(())
}

/// Put a function or global in the section called `name`, as written. (inkwell's `set_section`
/// prepends a comma to a name without one when the host is macOS, which is for Mach-O sections
/// only.)
#[allow(unsafe_code)]
pub(super) fn set_section_name(value: impl inkwell::values::AsValueRef, name: &str) {
    let Ok(name) = std::ffi::CString::new(name) else {
        return;
    };

    // SAFETY: `value` is a live function or global of the module and `name` is a NUL-terminated
    // string that LLVM copies.
    unsafe { inkwell::llvm_sys::core::LLVMSetSection(value.as_value_ref(), name.as_ptr()) };
}

/// Adds `text` to the module's assembly (inkwell's `set_inline_assembly` replaces it).
#[allow(unsafe_code)]
pub(super) fn append_module_asm(module: &inkwell::module::Module<'_>, text: &str) {
    // SAFETY: the module is live and LLVM copies the text, whose length is passed.
    unsafe {
        inkwell::llvm_sys::core::LLVMAppendModuleInlineAsm(
            module.as_mut_ptr(),
            text.as_ptr().cast(),
            text.len(),
        );
    }
}

/// The function attributes `Build_Options` asks for, on every function with a body.
pub(super) fn apply_codegen_attributes(
    context: &Context,
    module: &inkwell::module::Module,
    codegen: &Codegen,
    target: BuildTarget,
) {
    let apple = target.is_apple();
    let elf = !apple && !target.is_windows() && !target.is_wasm();
    let frame_pointer = match codegen.frame_pointers {
        Some(true) => Some("all"),
        // Apple's ABIs require frame records (`docs/language/build-system.md`).
        Some(false) if !apple => Some("none"),
        _ => None,
    };
    let enum_attr =
        |name: &str| context.create_enum_attribute(Attribute::get_named_enum_kind_id(name), 0);
    let always_inline = Attribute::get_named_enum_kind_id("alwaysinline");

    for function in module.get_functions() {
        if function.count_basic_blocks() == 0 {
            continue;
        }

        if codegen.function_sections == Some(true) && elf {
            let section = format!(".text.{}", function.get_name().to_string_lossy());

            set_section_name(function, &section);
        }

        if let Some(value) = frame_pointer {
            function.remove_string_attribute(AttributeLoc::Function, "frame-pointer");
            function.add_attribute(
                AttributeLoc::Function,
                context.create_string_attribute("frame-pointer", value),
            );
        }

        if codegen.no_red_zone {
            function.add_attribute(AttributeLoc::Function, enum_attr("noredzone"));
        }

        if codegen.disable_inlining == Some(true)
            && function
                .get_enum_attribute(AttributeLoc::Function, always_inline)
                .is_none()
        {
            function.add_attribute(AttributeLoc::Function, enum_attr("noinline"));
        }

        if codegen.tail_calls == Some(false) {
            function.add_attribute(
                AttributeLoc::Function,
                context.create_string_attribute("disable-tail-calls", "true"),
            );
        }
    }
}

/// Translate `program` to a single native object file at `path`.
pub fn emit_object(program: &Program, options: &Options, path: &Path) -> Result<(), String> {
    if options.codegen.writer == ObjectWriter::Tpde {
        let target = options.target.unwrap_or_else(jaic::target::Target::host);

        tpde::check(options, target)?;
        tpde::check_program(program, target)?;

        if tpde::assembly(program, target).is_some() {
            return Err(
                "TPDE cannot write this program as one object file: its assembly (fibers or \
                 `@Module_Asm`) needs an object of its own\nhelp: use `-backend llvm`"
                    .into(),
            );
        }
    }

    let instrumented = green::instrument(
        program,
        &options
            .target
            .unwrap_or_else(jaic::target::Target::host)
            .data_layout(),
    );
    let program = instrumented.as_ref().unwrap_or(program);

    emit_module(
        program,
        options,
        path,
        None,
        false,
        false,
        &inline_cuts(program, options),
    )
    .map(drop)
}

/// IR instructions per codegen unit below which splitting does not pay for itself.
pub(super) const INSTS_PER_UNIT: usize = 5_000;

/// The same for optimized builds, whose modules also run the optimizer. This is chosen by
/// runtime, not compile time: dividing before the optimizer loses inlining across modules, and
/// the loss is visible in real programs. Measured with `-codegen_units` on the runtime-project
/// benchmarks (minimum of 25 runs against the default): `jaison` ran 1.03x at 2 modules and
/// 1.07x at 4 and 8, `jai-xml` 1.00x at 2 and 1.03x at 4 and 8; raising the import budget to
/// 40% or 100% did not recover it. Compile time keeps falling with more modules (a 20,000
/// instruction program: 249 ms of codegen in 1 module, 126 in 2, 69 in 4, 54 in 8), so
/// splitting a program of this size more finely is only for code that does not need the
/// speed; `partition::classify` does that for failure code.
const OPT_INSTS_PER_UNIT: usize = 20_000;

/// IR instructions per unoptimized module above which a program gets more units than threads:
/// the threads then work through them in turn and free each module once written, which holds
/// peak memory to about the modules in flight (a 500k-line program peaked 37% lower).
const MAX_UNIT_INSTS: usize = 100_000;

/// Unoptimized units per core at most. A Mac with efficiency cores finishes equal shares at very
/// different times; with several units per thread the fast cores take more of them.
const UNITS_PER_CORE: usize = 3;

/// Most modules an unoptimized build is divided into.
const MAX_UNOPT_UNITS: usize = 64;

/// Most modules an optimized build is divided into before the optimizer. Capped by runtime like
/// `OPT_INSTS_PER_UNIT`: `examples/game2d` (290,000 instructions) took 684 ms of codegen at 8
/// modules and 602 ms at 10 on a 10-core machine, but the programs that measure the loss are
/// smaller, so the cap stays where it was verified.
const MAX_OPT_UNITS: usize = 8;

/// How many modules to split codegen into: `-codegen_units` when set, otherwise one
/// per 5,000 IR instructions (at most three per core) for unoptimized builds and one per 20,000
/// for optimized ones, which are divided by who calls whom and keep copies of small callees for
/// inlining (`partition.rs`). Sanitized builds stay whole, even under `-codegen_units`: on
/// Intel macOS the linker records only the first sanitized unit in the debug map, and the reports
/// lose the other units' lines.
fn codegen_units(program: &Program, options: &Options, cold_weight: usize) -> usize {
    if options.sanitize.any() || options.codegen.single_unit {
        return 1;
    }

    if let Some(n) = options.codegen.units {
        return n.max(1);
    }

    if options.emit_ir.is_some()
        || options.codegen.ir_after.is_some()
        || options.codegen.bitcode_after.is_some()
        || options.codegen.bitcode_before.is_some()
    {
        return 1;
    }

    // The cold module (`can_carve_cold`) is not optimized and not counted.
    let insts: usize = program
        .funcs
        .iter()
        .flatten()
        .map(func_weight)
        .sum::<usize>()
        .saturating_sub(cold_weight);
    let cores = jaic::pool::threads();

    if options.opt_level == OptLevel::O0 {
        if options.codegen.split_modules == Some(false) {
            return 1;
        }

        // A program past `MAX_UNIT_INSTS` per core gets more units than threads, so a module
        // is written and dropped (`emit_objects`) before all of the program is in memory.
        let most = if cores > 1 {
            cores * UNITS_PER_CORE
        } else {
            1
        };
        let by_size = (insts / INSTS_PER_UNIT).clamp(1, most);

        return by_size.max(insts / MAX_UNIT_INSTS).min(MAX_UNOPT_UNITS);
    }

    // Optimized builds split before the optimizer only when it is worth the code it loses
    // (`partition.rs`); wasm modules stay whole.
    let wasm = options.target.is_some_and(jaic::target::Target::is_wasm);

    if wasm {
        return 1;
    }

    (insts / OPT_INSTS_PER_UNIT).clamp(1, cores.min(MAX_OPT_UNITS))
}


/// IR instructions of cold code below which it stays in the optimized modules: a module of its
/// own costs a little to set up, link and delete.
const COLD_MIN: usize = 2_000;

/// Whether the code that runs only on failure may go to a module that is not optimized
/// (`partition::Graph`). Not where the build stays whole or reads its IR back.
fn can_carve_cold(options: &Options) -> bool {
    options.opt_level != OptLevel::O0
        && !options.sanitize.any()
        && !options.codegen.single_unit
        && options.codegen.units != Some(1)
        && options.emit_ir.is_none()
        && options.codegen.ir_after.is_none()
        && options.codegen.bitcode_after.is_none()
        && options.codegen.bitcode_before.is_none()
        && !options.target.is_some_and(jaic::target::Target::is_wasm)
}

/// The functions kept out of their callers in an optimized build (`partition::inline_cuts`).
pub(super) fn inline_cuts(program: &Program, options: &Options) -> Vec<bool> {
    if options.opt_level == OptLevel::O0 {
        return Vec::new();
    }

    partition::inline_cuts(program, partition::INLINE_CAP)
}

/// Translate `program` to native object files, splitting codegen across threads when it
/// is large. Returns the objects written: `path` itself, then `path.1.o`, `path.2.o`...; a TPDE
/// build ends with `path.asm.o` when the program has assembly (`tpde::assembly`).
pub fn emit_objects(
    program: &Program,
    options: &Options,
    path: &Path,
) -> Result<Vec<PathBuf>, String> {
    let target = options.target.unwrap_or_else(jaic::target::Target::host);

    if options.codegen.writer == ObjectWriter::Tpde {
        tpde::check(options, target)?;
        tpde::check_program(program, target)?;
    }

    let mut objects = emit_units(program, options, path)?;

    if options.codegen.writer == ObjectWriter::Tpde
        && let Some(text) = tpde::assembly(program, target)
    {
        let mut name = path.to_path_buf().into_os_string();

        name.push(".asm.o");
        let asm = PathBuf::from(name);

        tpde::write_assembly(&text, options, &asm)?;
        objects.push(asm);
    }

    Ok(objects)
}

/// The objects of `emit_objects`, one per codegen unit.
fn emit_units(program: &Program, options: &Options, path: &Path) -> Result<Vec<PathBuf>, String> {
    // WASI programs that start threads run them as green threads (`green.rs`).
    let instrumented = green::instrument(
        program,
        &options
            .target
            .unwrap_or_else(jaic::target::Target::host)
            .data_layout(),
    );
    let program = instrumented.as_ref().unwrap_or(program);

    let cuts = inline_cuts(program, options);
    let graph = (options.opt_level != OptLevel::O0)
        .then(|| partition::Graph::new(program, can_carve_cold(options)))
        .map(|g| {
            if g.cold_weight < COLD_MIN {
                g.without_cold()
            } else {
                g
            }
        });
    let cold_weight = graph.as_ref().map_or(0, |g| g.cold_weight);
    let units = codegen_units(program, options, cold_weight);

    if units == 1 && cold_weight == 0 {
        // A program too small to divide before the optimizer is optimized whole and only
        // machine code generation is split, unless `-codegen_units` asked for exactly one
        // unit. The objects then differ from one module's only in how many there are.
        let split = options.opt_level != OptLevel::O0
            && options.emit_ir.is_none()
            && !options.codegen.single_unit
            && options.codegen.units.is_none();
        return emit_module(program, options, path, None, split, true, &cuts);
    }

    let plan = match graph {
        Some(graph) => partition::plan(program, &graph, units),
        None => partition::flat(program, units),
    };
    // Nothing optimizes the module of cold code, and a build option that adds passes at `-O0`
    // does not apply to it.
    let cold_options = plan.cold_unit.map(|_| {
        let mut cold = options.clone();

        cold.opt_level = OptLevel::O0;
        cold.codegen.o0_passes = None;
        cold
    });
    let total = plan.imports.len();
    let paths: Vec<PathBuf> = (0..total)
        .map(|u| {
            if u == 0 {
                return path.to_path_buf();
            }

            // `split::emit` names the pieces of unit 0 `path.1.o`, `path.2.o`...
            let cold = plan.cold_unit == Some(u as u32);
            let mut name = path.to_path_buf().into_os_string();

            name.push(if cold {
                ".cold.o".to_string()
            } else {
                format!(".{u}.o")
            });
            PathBuf::from(name)
        })
        .collect();
    // With one optimized module, its machine code is still generated in parallel.
    let split_hot = units == 1 && options.codegen.units.is_none() && !options.sanitize.any();
    let written = jaic::pool::units(
        total,
        |u| {
            let shard = Shard {
                plan: &plan,
                index: u as u32,
            };
            // The last modules to start are kept alive, since the process links and exits next;
            // earlier ones are freed so their memory serves the units still to come.
            let leak = u + jaic::pool::threads() >= total;
            let options = match &cold_options {
                Some(cold) if plan.cold_unit == Some(u as u32) => cold,
                _ => options,
            };
            let split = split_hot && u == 0 && plan.cold_unit.is_some();

            emit_module(program, options, &paths[u], Some(shard), split, leak, &cuts)
        },
        || {},
    )
    .into_iter()
    .collect::<Result<Vec<Vec<PathBuf>>, String>>()?;
    let paths: Vec<PathBuf> = written.into_iter().flatten().collect();

    Ok(paths)
}
