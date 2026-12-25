//! Emitting objects and IR for a program, split into codegen units.
use std::path::{Path, PathBuf};

use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::context::Context;
use inkwell::memory_buffer::MemoryBuffer;
use inkwell::module::Module;
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::{FileType, TargetMachine};
use jaic::ir::{self, Program};
use jaic::target::Target as BuildTarget;
use jaic_native::backend::FeatureCopies;
use jaic_native::check_sanitizer_target;
use jaic_native::stages::{self, Stage};
use jaic_native::{Codegen, OptLevel, Options};

use super::lower::Shard;
use super::machine::{
    set_coverage_options, set_debug_options, set_vectorizer_options, target_machine,
    target_machine_with, verify_ir,
};
use super::object_cache::{Objects, write_object};
use super::partition::func_weight;
use super::{debuginfo, lower, module_units, partition, simd, split};
use crate::llvm_c;

/// A module that holds a part of the program.
#[derive(Clone, Copy)]
struct Part<'a> {
    shard: Shard<'a>,
    /// For a module of `module_units.rs`: what those modules share.
    units: Option<&'a ModuleUnits>,
}

/// Lower `program` (or one `part` of it) to one LLVM module and write it as an object file.
/// With `split_after_opt`, an optimized module large enough is written as several objects
/// in parallel (`split.rs`); the objects written are returned. The time each step takes goes to
/// its [`Stage`]; what no other stage claims (setting up and tearing down the module, verifying,
/// writing IR) is [`Stage::Unit`].
///
/// With `Part::units`, the module is one of `module_units.rs`: it is optimized from its bitcode, read
/// back into a context of its own, and its object is taken from and given to the kept ones if
/// there are any (`object_cache.rs`).
fn emit_module(
    program: &Program,
    options: &Options,
    path: &Path,
    part: Option<Part<'_>>,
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

    let context = Context::create();

    if !wants_ir_text(options) {
        llvm_c::discard_value_names(&context);
    }

    if options.debug_info {
        set_debug_options();
    }

    let module = context.create_module("jai");

    module.set_triple(&triple);
    module.set_data_layout(&machine.get_target_data().get_data_layout());
    let debug = options.debug_info.then(|| {
        (
            debuginfo::DebugFormat::for_target(build_target),
            options.opt_level != OptLevel::O0,
        )
    });

    // Time claimed by the other stages; the rest of the unit's time is `Stage::Unit`.
    let mut claimed = std::time::Duration::ZERO;

    claim(Stage::Lower, &mut claimed, || {
        lower::lower_program(
            &context,
            &module,
            program,
            &lower::LowerOptions {
                arch,
                target: build_target,
                shard: part.map(|p| p.shard),
                debug,
                unoptimized: options.opt_level == OptLevel::O0,
                no_inline,
                simd: simd::Target::resolve(
                    arch,
                    &machine.get_cpu().to_string_lossy(),
                    &machine.get_feature_string().to_string_lossy(),
                ),
                features: &machine.get_feature_string().to_string_lossy(),
            },
        )?;

        apply_abi_unwind_attributes(&context, &module, arch)
    })?;
    let unit = part.map_or(0, |p| p.shard.index);

    if let Some(ir_path) = &options.emit_ir {
        write_ir(&module, &unit_path(ir_path, unit))?;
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

    let suffix = lower::output_suffix(program);
    let output = Output {
        machine: &machine,
        options,
        passes: pass_pipeline(options),
        path,
        unit,
        arch,
        target: build_target,
        split_after_opt,
        suffix: &suffix,
    };
    let written = if let Some(units) = part.and_then(|p| p.units) {
        let bitcode = module.write_bitcode_to_memory();

        drop(module);
        units.object(&output, &bitcode, &mut claimed)?
    } else {
        let written = output.write(&context, &module, &mut claimed, None)?;

        // Tearing down a large module takes about as long as writing its object, and the process
        // links and exits next (`crates/jaic/src/lib.rs`).
        if leak {
            std::mem::forget(module);
            std::mem::forget(context);
            std::mem::forget(machine);
        }

        written
    };

    stages::record(
        Stage::Unit,
        started,
        started.elapsed().saturating_sub(claimed),
    );
    Ok(written)
}

/// The passes a module goes through, as LLVM's pipeline text; empty for none.
fn pass_pipeline(options: &Options) -> String {
    let mut passes: Vec<&str> = options.opt_level.pipeline().into_iter().collect();

    passes.extend(options.sanitize.passes(options.opt_level));

    if options.opt_level == OptLevel::O0
        && let Some(p) = &options.codegen.o0_passes
    {
        passes.push(p);
    }

    passes.join(",")
}

/// Runs `work` as part of `stage` and adds the time it took to `claimed`.
fn claim<T>(stage: Stage, claimed: &mut std::time::Duration, work: impl FnOnce() -> T) -> T {
    let at = std::time::Instant::now();
    let result = stages::time(stage, work);

    *claimed += at.elapsed();
    result
}

/// How a lowered module becomes object files.
struct Output<'a> {
    machine: &'a TargetMachine,
    options: &'a Options,
    passes: String,
    path: &'a Path,
    /// The number of the module's codegen unit.
    unit: u32,
    arch: jaic::abi::Arch,
    target: BuildTarget,
    split_after_opt: bool,
    /// `lower::output_suffix` of the program.
    suffix: &'a str,
}

/// What the modules of a `module_units.rs` build share.
struct ModuleUnits {
    /// The objects kept between builds, if any are.
    objects: Option<Objects>,
}

impl ModuleUnits {
    /// Makes the object of the module `bitcode` holds, or takes the one kept for it. The module is
    /// optimized from that text and nothing else, kept objects or not: what the key says is all
    /// the optimizer is given.
    fn object(
        &self,
        output: &Output<'_>,
        bitcode: &MemoryBuffer,
        claimed: &mut std::time::Duration,
    ) -> Result<Vec<PathBuf>, String> {
        let objects = self.objects.as_ref().map(|objects| {
            let key = objects.key(
                bitcode.as_slice(),
                output.options,
                &output.passes,
                output.machine,
            );

            (objects, key)
        });

        if let Some((objects, key)) = &objects
            && let Some(object) = objects.get(key)
        {
            write_object(output.path, object)?;
            return Ok(vec![output.path.to_path_buf()]);
        }

        let context = Context::create();

        llvm_c::discard_value_names(&context);

        let module =
            Module::parse_bitcode_from_buffer(bitcode, &context).map_err(|e| e.to_string())?;
        // The object is taken from LLVM's memory and not read back from its path, which another
        // build writing the same output may have replaced.
        let mut made = None;
        let written = output.write(&context, &module, claimed, Some(&mut made))?;

        if let Some((objects, key)) = objects
            && let Some(object) = made
        {
            objects.put(key, object.as_slice().to_vec());
        }

        Ok(written)
    }
}

impl Output<'_> {
    /// Optimizes `module` and writes its object, or its objects when the machine code is split.
    /// With `made`, the module is written as one object, which is also left there.
    fn write<'ctx>(
        &self,
        context: &'ctx Context,
        module: &Module<'ctx>,
        claimed: &mut std::time::Duration,
        made: Option<&mut Option<MemoryBuffer>>,
    ) -> Result<Vec<PathBuf>, String> {
        let Output {
            machine,
            options,
            path,
            unit,
            arch,
            target,
            ..
        } = *self;

        if !self.passes.is_empty() {
            set_vectorizer_options();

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

            claim(Stage::Optimize, claimed, || {
                module
                    .run_passes(&self.passes, machine, pass_options)
                    .map_err(|e| e.to_string())
            })?;
        }

        // Instrumentation/optimization can introduce definitions. They have the same ABI
        // obligations as source functions, including when a pass ignores synthesis defaults.
        apply_abi_unwind_attributes(context, module, arch)?;

        if let Some(path) = &options.codegen.ir_after {
            write_ir(module, &unit_path(path, unit))?;
        }

        if let Some(path) = &options.codegen.bitcode_after
            && !module.write_bitcode_to_path(unit_path(path, unit))
        {
            return Err(format!("could not write `{}`", path.display()));
        }

        if self.split_after_opt && !options.sanitize.any() {
            let units = split::units_for(module, options.codegen.split_units);

            if units > 1 {
                let make = || target_machine(options).map(|(machine, ..)| machine);
                let fibers = jaic::fiber::module_asm(arch, target.is_apple());

                return claim(Stage::Emit, claimed, || {
                    split::emit(
                        module,
                        units,
                        path,
                        target.is_windows(),
                        fibers.as_deref(),
                        self.suffix,
                        &make,
                    )
                });
            }
        }

        let spare;
        let machine = if arch == jaic::abi::Arch::X86 && llvm_c::needs_spare_registers(module) {
            spare = target_machine_with(options, true)?.0;
            &spare
        } else {
            machine
        };

        claim(Stage::Emit, claimed, || {
            let Some(made) = made else {
                return machine
                    .write_to_file(module, FileType::Object, path)
                    .map_err(|e| e.to_string());
            };
            let object = machine
                .write_to_memory_buffer(module, FileType::Object)
                .map_err(|e| e.to_string())?;

            write_object(path, object.as_slice())?;
            *made = Some(object);
            Ok(())
        })?;

        Ok(vec![path.to_path_buf()])
    }
}

/// Write `module` as text at `path`.
fn write_ir(module: &Module<'_>, path: &Path) -> Result<(), String> {
    // LLVM gives the system's reason alone, so the file is named here.
    module.print_to_file(path).map_err(|e| {
        format!(
            "could not write `{}`: {}",
            jaic::display_path(path),
            e.to_string().trim_end()
        )
    })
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
        // Apple's ABIs require frame records (`docs/spec/modules/build-system.md`).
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

            llvm_c::set_section_name(function, &section);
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

/// The program code generation reads and the pass that may change it: the caller's with the
/// caller's `copies`, or the green-threads copy made here with this side's own pass, so that each
/// is changed by the code whose allocator holds it.
fn owned_by<'a>(
    program: &'a mut Program,
    instrumented: Option<&'a mut Program>,
    copies: FeatureCopies,
) -> (&'a mut Program, FeatureCopies) {
    match instrumented {
        Some(own) => (own, jaic::ir::add_feature_copies),
        None => (program, copies),
    }
}

/// The `#target_features` copies of `inline` procedures that a build with `options` needs
/// (`jaic::ir::add_feature_copies`), added to `program`.
fn add_feature_copies(
    program: &mut Program,
    options: &Options,
    copies: FeatureCopies,
) -> Result<(), String> {
    if program
        .funcs
        .iter()
        .flatten()
        .all(|f| f.target_features.is_none())
    {
        return Ok(());
    }

    let (machine, _, _, arch) = target_machine(options)?;
    let build = simd::Target::resolve(
        arch,
        &machine.get_cpu().to_string_lossy(),
        &machine.get_feature_string().to_string_lossy(),
    );

    copies(program, &|extra| {
        simd::function_features(arch, "", extra)
            .is_some_and(|extra| build.extended(&extra).features != build.features)
    });
    Ok(())
}

/// Translate `program` to a single native object file at `path`. A `#target_features` caller of
/// an `inline` procedure may be given a copy of it in `program`.
pub fn emit_object(program: &mut Program, options: &Options, path: &Path) -> Result<(), String> {
    emit_object_with(program, options, path, jaic::ir::add_feature_copies)
}

/// [`emit_object`] for the separately loaded library, which changes `program` only through the
/// driver's `copies` (`jaic_native::backend`).
pub fn emit_object_with(
    program: &mut Program,
    options: &Options,
    path: &Path,
    copies: FeatureCopies,
) -> Result<(), String> {
    let mut instrumented = jaic::ir::green::instrument(
        program,
        options.target.unwrap_or_else(jaic::target::Target::host),
    );
    let (program, copies) = owned_by(program, instrumented.as_mut(), copies);

    add_feature_copies(program, options, copies)?;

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

/// IR instructions per unoptimized module above which a program gets more than `UNOPT_UNITS`:
/// the threads work through them in turn and free each module once written, which holds
/// peak memory to about the modules in flight (a 500k-line program peaked 37% lower).
const MAX_UNIT_INSTS: usize = 100_000;

/// Most unoptimized units for a program whose modules stay below `MAX_UNIT_INSTS`: three for each
/// of eight cores. A Mac with efficiency cores finishes equal shares at very different times; with
/// several units per thread the fast cores take more of them.
const UNOPT_UNITS: usize = 24;

/// Most modules an unoptimized build is divided into.
const MAX_UNOPT_UNITS: usize = 64;

/// Most modules an optimized build is divided into before the optimizer. Capped by runtime like
/// `OPT_INSTS_PER_UNIT`: `examples/game2d` (290,000 instructions) took 684 ms of codegen at 8
/// modules and 602 ms at 10 on a 10-core machine, but the programs that measure the loss are
/// smaller, so the cap stays where it was verified.
const MAX_OPT_UNITS: usize = 8;

/// How many modules to split codegen into: `-codegen_units` when set, otherwise one
/// per 5,000 IR instructions (at most `UNOPT_UNITS`) for unoptimized builds and one per 20,000
/// for optimized ones, which are divided by who calls whom and keep copies of small callees for
/// inlining (`partition.rs`). Sanitized builds stay whole, even under `-codegen_units`: on
/// Intel macOS the linker records only the first sanitized unit in the debug map, and the reports
/// lose the other units' lines.
///
/// The number of threads has no say: what is divided how decides what is inlined where, and a
/// program must build to the same bytes on every machine.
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

    if options.opt_level == OptLevel::O0 {
        if options.codegen.split_modules == Some(false) {
            return 1;
        }

        // A very large program gets more units, so a module is written and dropped
        // (`emit_objects`) before all of the program is in memory.
        let by_size = (insts / INSTS_PER_UNIT).clamp(1, UNOPT_UNITS);

        return by_size.max(insts / MAX_UNIT_INSTS).min(MAX_UNOPT_UNITS);
    }

    // Optimized builds split before the optimizer only when it is worth the code it loses
    // (`partition.rs`); wasm modules stay whole.
    let wasm = options.target.is_some_and(jaic::target::Target::is_wasm);

    if wasm {
        return 1;
    }

    (insts / OPT_INSTS_PER_UNIT).clamp(1, MAX_OPT_UNITS)
}


/// IR instructions of cold code below which it stays in the optimized modules: a module of its
/// own costs a little to set up, link and delete.
const COLD_MIN: usize = 2_000;

/// Whether the code that runs only on failure may go to a module that is not optimized
/// (`partition::Graph`). Not where the build stays whole or reads its IR back.
fn can_carve_cold(options: &Options) -> bool {
    can_divide(options)
        && options.codegen.units != Some(1)
        && (options.emit_ir.is_none() || by_module(options))
}

/// Whether an optimized build may be divided before the optimizer.
fn can_divide(options: &Options) -> bool {
    options.opt_level != OptLevel::O0
        && !options.sanitize.any()
        && !options.codegen.single_unit
        && options.codegen.ir_after.is_none()
        && options.codegen.bitcode_after.is_none()
        && options.codegen.bitcode_before.is_none()
        && !options.target.is_some_and(jaic::target::Target::is_wasm)
}

/// Whether the build is divided by source folder (`module_units.rs`): when it is asked to be, and
/// nothing needs it whole or asks for a number of modules.
fn by_module(options: &Options) -> bool {
    options.codegen.module_units && options.codegen.units.is_none() && can_divide(options)
}

/// The functions kept out of their callers in an optimized build (`partition::inline_cuts`).
pub(super) fn inline_cuts(program: &Program, options: &Options) -> Vec<bool> {
    if options.opt_level == OptLevel::O0 {
        return Vec::new();
    }

    partition::inline_cuts(program, partition::INLINE_CAP)
}

/// Translate `program` to native object files, splitting codegen across threads when it
/// is large. Returns the objects written: `path` itself, then `path.1.o`, `path.2.o`...
pub fn emit_objects(
    program: &mut Program,
    options: &Options,
    path: &Path,
) -> Result<Vec<PathBuf>, String> {
    emit_objects_with(program, options, path, jaic::ir::add_feature_copies)
}

/// [`emit_objects`] for the separately loaded library, as [`emit_object_with`].
pub fn emit_objects_with(
    program: &mut Program,
    options: &Options,
    path: &Path,
    copies: FeatureCopies,
) -> Result<Vec<PathBuf>, String> {
    // WASI programs that start threads run them as green threads (`jaic::ir::green`).
    let mut instrumented = jaic::ir::green::instrument(
        program,
        options.target.unwrap_or_else(jaic::target::Target::host),
    );
    let (program, copies) = owned_by(program, instrumented.as_mut(), copies);

    add_feature_copies(program, options, copies)?;

    let cuts = inline_cuts(program, options);
    let graph = (options.opt_level != OptLevel::O0)
        .then(|| partition::Graph::new(program, can_carve_cold(options)))
        .map(|g| {
            // Without a least size, an edit that crosses it would move code between modules.
            if g.cold_weight < COLD_MIN && !by_module(options) {
                g.without_cold()
            } else {
                g
            }
        });
    let cold_weight = graph.as_ref().map_or(0, |g| g.cold_weight);
    let units = codegen_units(program, options, cold_weight);

    let module_units = by_module(options).then(|| ModuleUnits {
        objects: Objects::open(options),
    });

    if module_units.is_none() && units == 1 && cold_weight == 0 {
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
        Some(graph) if module_units.is_some() => module_units::plan(program, &graph),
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
    let split_hot = module_units.is_none()
        && units == 1
        && options.codegen.units.is_none()
        && !options.sanitize.any();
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

            emit_module(
                program,
                options,
                &paths[u],
                Some(Part {
                    shard,
                    units: module_units.as_ref(),
                }),
                split,
                leak,
                &cuts,
            )
        },
        || {},
    )
    .into_iter()
    .collect::<Result<Vec<Vec<PathBuf>>, String>>()?;

    if let Some(objects) = module_units.and_then(|m| m.objects) {
        objects.flush();
    }

    Ok(written.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use jaic_native::ObjectCache;

    use super::*;

    /// What is kept is what LLVM made, not what is at the object's path: another build writing
    /// the same output may have replaced that file, and its object would be kept under this
    /// build's key for every build after it.
    #[test]
    fn the_kept_object_is_the_one_made_whatever_its_path_then_holds() {
        let dir = test_support::TempDir::new("jaic-llvm-kept-object");
        let options = Options {
            opt_level: OptLevel::O2,
            object_cache: Some(ObjectCache::new(dir.path().to_path_buf(), 1)),
            ..Options::default()
        };
        let (machine, triple, target, arch) = target_machine(&options).unwrap();
        let context = Context::create();
        let module = context.create_module("m");

        module.set_triple(&triple);

        let builder = context.create_builder();
        let function = module.add_function("f", context.void_type().fn_type(&[], false), None);

        builder.position_at_end(context.append_basic_block(function, "entry"));
        builder.build_return(None).unwrap();

        let bitcode = module.write_bitcode_to_memory();
        let units = ModuleUnits {
            objects: Objects::open(&options),
        };
        // A path that holds nothing once it is written.
        let nowhere = if cfg!(windows) {
            "NUL"
        } else {
            "/dev/null"
        };
        let output = Output {
            machine: &machine,
            options: &options,
            passes: pass_pipeline(&options),
            path: Path::new(nowhere),
            unit: 0,
            arch,
            target,
            split_after_opt: false,
            suffix: "",
        };

        let mut claimed = std::time::Duration::ZERO;

        units.object(&output, &bitcode, &mut claimed).unwrap();

        let objects = units.objects.expect("the loaded LLVM can be told apart");
        let key = objects.key(bitcode.as_slice(), &options, &output.passes, &machine);

        objects.flush();

        let kept = Objects::open(&options).unwrap();

        assert!(kept.get(&key).is_some_and(|object| !object.is_empty()));
    }
}
