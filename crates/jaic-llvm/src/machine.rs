//! Target machines: triples, CPUs and features, and coverage options.
use inkwell::targets::{
    CodeModel, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple,
};
use jaic::target::Target as BuildTarget;
use jaic_native::{OptLevel, Options};

use crate::llvm_c;

/// `sancov-module` takes its options from LLVM's command-line registry, not from pipeline
/// parameters. A `-coverage` build numbers every basic block (level 2) with a guard and a row in
/// the PC table; a `fuzzer` build uses edge coverage (level 3) in inline 8-bit counters, the PC
/// table and traced compares. The registry is process-wide, so it is set once, by the first
/// build that asks: one process builds with one of the two.
pub(super) fn set_coverage_options(fuzzer: bool) {
    static OPTIONS: std::sync::Once = std::sync::Once::new();
    OPTIONS.call_once(|| {
        let flags: &[&str] = if fuzzer {
            &[
                "-sanitizer-coverage-level=3",
                "-sanitizer-coverage-inline-8bit-counters",
                "-sanitizer-coverage-pc-table",
                "-sanitizer-coverage-trace-compares",
            ]
        } else {
            &[
                "-sanitizer-coverage-level=2",
                "-sanitizer-coverage-trace-pc-guard",
                "-sanitizer-coverage-pc-table",
                // Pruning leaves a block that only runs after another one without a counter,
                // so the reader would give its lines to whichever counted block is placed
                // before it.
                "-sanitizer-coverage-prune-blocks=0",
            ]
        };

        llvm_c::parse_command_line_options(
            &std::iter::once("jaic")
                .chain(flags.iter().copied())
                .collect::<Vec<_>>(),
        );
    });
}

/// Options of the loop vectorizer's cost model that no `PassBuilderOptions` setter reaches. The
/// registry is process-wide, so they are set once, before the first optimized build.
///
/// A scalar loop that is not vectorized can still be interleaved (unrolled with independent
/// copies). `AArch64` asks for four, which makes the vectorizer divide to count the trips before the
/// loop and run a remainder loop after it: on a loop with a run-time stride and many short trips,
/// like the inner loop of a sieve, that is 40% more instructions and no copy overlaps anything the
/// core did not already overlap. x86-64 already declines these loops, so nothing there changes. On
/// Linux arm64, `benchmarks/runtime/sieve.jai` takes 1.2x as long without the option as with it.
pub(super) fn set_vectorizer_options() {
    static OPTIONS: std::sync::Once = std::sync::Once::new();
    OPTIONS.call_once(|| {
        llvm_c::parse_command_line_options(&["jaic", "-force-target-max-scalar-interleave=1"]);
    });
}

/// No name index in the DWARF (`.debug_names`). LLVM writes one per object and the linkers
/// only append them, and gdb refuses such a section with a warning at every start, so debuggers
/// index the DWARF themselves, as for Clang's output. Set before the first build with debug
/// information and for the whole process, so a build does not depend on those before it.
pub(super) fn set_debug_options() {
    static OPTIONS: std::sync::Once = std::sync::Once::new();
    OPTIONS.call_once(|| {
        llvm_c::parse_command_line_options(&["jaic", "-accel-tables=Disable"]);
    });
}

/// The host triple. On macOS LLVM's default names the Darwin kernel version; objects are built
/// for a deployment target instead (`jaic_native::macos_deployment_target`).
fn host_triple(macos_version: Option<&str>) -> TargetTriple {
    let default = TargetMachine::get_default_triple();
    let text = default.as_str().to_string_lossy().into_owned();

    match text.split_once("-apple-darwin") {
        Some((arch, _)) => {
            let version = jaic_native::macos_deployment_target(macos_version);
            TargetTriple::create(&format!("{arch}-apple-macosx{version}"))
        }
        None => default,
    }
}

/// The LLVM CPU name and feature string for a build for `target`, from
/// `llvm_options.target_system_cpu` / `target_system_features`.
///
/// Without a CPU a build targets the oldest CPU its triple runs on, never the build machine's:
/// a program built on a runner with AVX-512 must still run on one without it (release jaifmt
/// is built on one CI machine and run on others). `"native"` opts into the build machine's CPU
/// and features.
pub(super) fn cpu_and_features(
    cpu: Option<&str>,
    features: Option<&str>,
    target: BuildTarget,
) -> (String, String) {
    let mut features = features.unwrap_or_default().to_string();
    let cpu = match cpu.filter(|c| !c.is_empty()) {
        Some("native") => {
            let host = TargetMachine::get_host_cpu_features().to_string();

            features = if features.is_empty() {
                host
            } else {
                format!("{host},{features}")
            };
            TargetMachine::get_host_cpu_name().to_string()
        }
        Some(cpu) => cpu.to_string(),
        None => baseline_cpu(target).to_string(),
    };

    // wasm: `memory.copy`/`memory.fill` for memcpy and memset. Without them LLVM calls
    // `memmove`, which Wasi_Runtime implements with that same intrinsic. Only an explicit
    // `-bulk-memory` turns them off.
    if target.is_wasm() && !features.contains("bulk-memory") {
        if !features.is_empty() {
            features.push(',');
        }

        features.push_str("+bulk-memory");
    }

    // Freestanding code starts with the MMU off, where every access is to Device memory and an
    // unaligned one faults. A board that turns the MMU on can pass `-strict-align`.
    // (AVR has no unaligned-access feature to set: nothing there is aligned.)
    if target.is_freestanding()
        && matches!(
            target.cpu,
            jaic::target::TargetCpu::Arm64 | jaic::target::TargetCpu::Arm
        )
        && !features.contains("strict-align")
    {
        if !features.is_empty() {
            features.push(',');
        }

        features.push_str("+strict-align");
    }

    (cpu, features)
}

/// The oldest CPU every machine running `target` has: x86-64 (SSE2) on x86-64, the Pentium 4 (SSE2) on i686, the M1 on arm64
/// macOS (macOS 11, the deployment target, runs only on Apple silicon there), the A11 on arm64 iOS, and LLVM's
/// `generic` (armv8-a, the wasm MVP) elsewhere.
pub(super) fn baseline_cpu(target: BuildTarget) -> &'static str {
    use jaic::target::{TargetAbi, TargetCpu};

    if let (TargetCpu::Arm, TargetAbi::CortexM(core)) = (target.cpu, target.abi) {
        return core.llvm_cpu();
    }

    match (target.cpu, target.is_apple()) {
        // Every Intel Mac (and Rosetta) has SSSE3.
        (TargetCpu::X64, true) => "core2",
        // The oldest iPhone iOS 16 runs on (the A11), whose build the simulator on an M-series Mac
        // runs as well.
        (TargetCpu::Arm64, true) if target.is_ios() => "apple-a11",
        (TargetCpu::X64, false) => "x86-64",
        // `generic` 32-bit x86 has no SSE2, so `float64` math would run on the x87 unit in extended
        // precision and round twice. Every x86 machine since 2001 has SSE2.
        (TargetCpu::X86, _) => "pentium4",
        (TargetCpu::Arm64, true) => "apple-m1",
        _ => "generic",
    }
}

/// The target machine for `options`, and what it targets.
pub(super) fn target_machine(
    options: &Options,
) -> Result<(TargetMachine, TargetTriple, BuildTarget, jaic::abi::Arch), String> {
    target_machine_with(options, false)
}

/// [`target_machine`] for a module of which `llvm_c::needs_spare_registers` says `spare_registers`.
pub(super) fn target_machine_with(
    options: &Options,
    spare_registers: bool,
) -> Result<(TargetMachine, TargetTriple, BuildTarget, jaic::abi::Arch), String> {
    // Target registration writes process-wide tables: once, not from every codegen thread.
    static TARGETS: std::sync::Once = std::sync::Once::new();
    TARGETS.call_once(|| {
        // Only the backends `BuildTarget::arch` accepts: initialising all of them would make
        // the static link keep every LLVM backend. A new architecture that every LLVM release has
        // gets an inkwell `target-*` feature and a call here; one that some releases lack gets an
        // `OPTIONAL` entry in build.rs and `initialize_optional_backends` (SystemZ, PowerPC and AVR,
        // which the official Windows releases don't have). No
        // disassembler: nothing reads machine code back. The asm parser is needed for inline asm.
        let config = InitializationConfig {
            disassembler: false,
            ..InitializationConfig::default()
        };

        Target::initialize_x86(&config);
        Target::initialize_aarch64(&config);
        Target::initialize_webassembly(&config);
        Target::initialize_arm(&config);
        llvm_c::initialize_optional_backends();
    });
    let (triple, build_target) = match options.target {
        Some(t) => (TargetTriple::create(&t.to_string()), t),
        None => (
            host_triple(options.codegen.macos_version.as_deref()),
            BuildTarget::host(),
        ),
    };
    let arch = build_target
        .arch()
        .ok_or_else(|| format!("unsupported target architecture in '{build_target}'"))?;
    let target = Target::from_triple(&triple).map_err(|e| {
        format!(
            "{e}: the LLVM this jaic was built with has no backend for '{build_target}'; \
             build jaic against an LLVM that has it (the official Windows releases have no SystemZ, PowerPC or AVR backend)"
        )
    })?;
    let (cpu, features) = cpu_and_features(
        options.cpu.as_deref(),
        options.features.as_deref(),
        build_target,
    );
    // A wasm module is linked statically; PIC would ask for Emscripten-style dynamic linking.
    let reloc = if arch.is_wasm() {
        RelocMode::Static
    } else {
        RelocMode::PIC
    };
    let level = options.codegen.machine_level.unwrap_or(options.opt_level);
    let machine = target
        .create_target_machine(
            &triple,
            &cpu,
            &features,
            llvm_level(unoptimized_machine_level(
                arch,
                options,
                level,
                spare_registers,
            )),
            reloc,
            CodeModel::Default,
        )
        .ok_or("could not create a target machine")?;

    if level == OptLevel::O0 && !arch.is_wasm() {
        llvm_c::use_fast_isel(&machine);
    }

    Ok((machine, triple, build_target, arch))
}

/// The level the target machine of a wasm, AVR or 32-bit x86 module runs at. LLVM's WebAssembly
/// backend gives every virtual register its own local at `None` (register coloring and
/// stackification are skipped), so an unoptimized module whose function inlines a lot of code (the
/// `#asm` of an x86 hash, emulated instruction by instruction) passes the engines' limit of 50000
/// locals per function. One level up shares locals and still leaves the IR as unoptimized as it
/// was; a machine level the program chose with `machine_code_optimization_setting` is kept as it is.
///
/// 32-bit x86 gets the same step only for a module that needs it (`spare_registers`): its
/// position-independent code keeps `ebx` for the GOT, and the fast register allocator that `None`
/// selects runs out of registers for a 64-bit `cmpxchg8b` (`ran out of registers during register
/// allocation`). The next level uses the greedy allocator and the IR stays unoptimized, but its
/// instruction selection takes several times as long, so other modules stay at `None`. AVR, which
/// has 32 byte registers, always gets the step: the fast allocator cannot hold the 64-bit values of
/// an unoptimized function.
fn unoptimized_machine_level(
    arch: jaic::abi::Arch,
    options: &Options,
    level: OptLevel,
    spare_registers: bool,
) -> OptLevel {
    let needs_better_allocator = arch.is_wasm()
        || arch == jaic::abi::Arch::Avr
        || (arch == jaic::abi::Arch::X86 && spare_registers);

    if needs_better_allocator && level == OptLevel::O0 && options.codegen.machine_level.is_none() {
        OptLevel::O1
    } else {
        level
    }
}

/// Whether to run the LLVM IR verifier on each module before code generation. It costs about
/// 6% of an unoptimized build, so it runs in debug builds of jaic (and so under `cargo test`)
/// and with `-dev_verify_ir`; a release jaic skips it.
pub(super) fn verify_ir(options: &Options) -> bool {
    options.codegen.verify_ir.unwrap_or(cfg!(debug_assertions))
}

/// The target machine's optimization level for `level`.
fn llvm_level(level: OptLevel) -> inkwell::OptimizationLevel {
    use inkwell::OptimizationLevel;

    match level {
        OptLevel::O0 => OptimizationLevel::None,
        OptLevel::O1 => OptimizationLevel::Less,
        OptLevel::O2 | OptLevel::Os | OptLevel::Oz => OptimizationLevel::Default,
        OptLevel::O3 => OptimizationLevel::Aggressive,
    }
}

#[cfg(test)]
mod tests {
    use jaic::abi::Arch;
    use jaic_native::Codegen;

    use super::*;

    #[test]
    fn an_unoptimized_32_bit_x86_module_gets_a_higher_level_only_when_it_needs_registers() {
        let options = Options::default();
        let level = |spare| unoptimized_machine_level(Arch::X86, &options, OptLevel::O0, spare);

        assert_eq!(level(false), OptLevel::O0);
        assert_eq!(level(true), OptLevel::O1);
    }

    #[test]
    fn an_unoptimized_wasm_module_gets_register_coloring_unless_the_program_chose_a_level() {
        let options = Options::default();

        assert_eq!(
            unoptimized_machine_level(Arch::Wasm, &options, OptLevel::O0, false),
            OptLevel::O1
        );
        assert_eq!(
            unoptimized_machine_level(Arch::X86_64, &options, OptLevel::O0, false),
            OptLevel::O0
        );
        assert_eq!(
            unoptimized_machine_level(Arch::Wasm, &options, OptLevel::O2, false),
            OptLevel::O2
        );
        let chosen = Options {
            codegen: Codegen {
                machine_level: Some(OptLevel::O0),
                ..Codegen::default()
            },
            ..Options::default()
        };

        assert_eq!(
            unoptimized_machine_level(Arch::Wasm, &chosen, OptLevel::O0, false),
            OptLevel::O0
        );
    }

    /// `DataLayout` and LLVM must agree on every scalar the compiler lays out, or the data it
    /// emits would not match the code LLVM generates for it.
    #[test]
    fn the_data_layout_agrees_with_llvms_for_every_supported_triple() {
        use inkwell::context::Context;
        use inkwell::targets::ByteOrdering;
        // Registers the targets.
        target_machine(&Options::default()).expect("a host target machine");
        let context = Context::create();
        let mut triples = vec![
            "x86_64-unknown-linux-gnu",
            "x86_64-unknown-linux-musl",
            "aarch64-unknown-linux-gnu",
            "x86_64-pc-windows-msvc",
            "aarch64-pc-windows-msvc",
            "x86_64-apple-macosx11.0",
            "aarch64-apple-macosx11.0",
            "wasm64-unknown-wasi",
            "wasm32-wasi",
            "wasm32-unknown-unknown",
            "i686-unknown-linux-gnu",
            "i686-unknown-linux-musl",
            "armv7-unknown-linux-gnueabihf",
            "thumbv7em-none-eabihf",
            "thumbv8m.main-none-eabihf",
        ];

        // The backends some LLVM builds leave out (official Windows releases have none).
        if cfg!(llvm_backend = "systemz") {
            triples.push("s390x-unknown-linux-gnu");
        }

        if cfg!(llvm_backend = "powerpc") {
            triples.push("powerpc64-unknown-linux-gnu");
        }

        if cfg!(llvm_backend = "avr") {
            triples.push("avr-none-elf");
        }

        for triple in triples {
            let ours = BuildTarget::parse(triple).unwrap().data_layout();
            let llvm_triple =
                TargetTriple::create(&BuildTarget::parse(triple).unwrap().to_string());
            let target = Target::from_triple(&llvm_triple).unwrap();
            let machine = target
                .create_target_machine(
                    &llvm_triple,
                    "generic",
                    "",
                    inkwell::OptimizationLevel::None,
                    RelocMode::Static,
                    CodeModel::Default,
                )
                .unwrap();
            let data = machine.get_target_data();
            let size_align = |ty: &dyn inkwell::types::AnyType<'_>| {
                let ty = ty.as_any_type_enum();
                (data.get_abi_size(&ty), data.get_abi_alignment(&ty) as u64)
            };
            let ints = [
                context.i8_type(),
                context.i16_type(),
                context.i32_type(),
                context.i64_type(),
            ];

            for (bytes, ty) in [1u64, 2, 4, 8].into_iter().zip(ints) {
                let (size, align) = size_align(&ty);

                assert_eq!(size, bytes, "{triple}: i{} size", bytes * 8);
                assert_eq!(
                    align,
                    ours.int_align_of(bytes),
                    "{triple}: i{} align",
                    bytes * 8
                );
            }

            let (size, align) = size_align(&context.f32_type());

            assert_eq!((size, align), (4, ours.float_align_of(4)), "{triple}: f32");
            let (size, align) = size_align(&context.f64_type());

            assert_eq!((size, align), (8, ours.float_align_of(8)), "{triple}: f64");
            let pointer = context.ptr_type(inkwell::AddressSpace::default());
            let (size, align) = size_align(&pointer);

            assert_eq!(size, ours.ptr_bytes(), "{triple}: pointer size");
            assert_eq!(align, ours.pointer_align as u64, "{triple}: pointer align");

            if matches!(ours.f80_size, 12 | 16) && triple.starts_with(['x', 'i']) {
                let (size, align) = size_align(&context.x86_f80_type());

                assert_eq!(
                    (size, align),
                    (ours.f80_size as u64, ours.f80_align as u64),
                    "{triple}: x86_fp80"
                );
            }

            let big = data.get_byte_ordering() == ByteOrdering::BigEndian;

            assert_eq!(
                ours.endian == jaic::layout::Endian::Big,
                big,
                "{triple}: byte order"
            );
        }
    }
}
