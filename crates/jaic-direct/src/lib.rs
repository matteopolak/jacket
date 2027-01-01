//! `-backend direct`: jaic IR to machine code in one pass, with no code generator library.
//!
//! A function is lowered by [`func::lower::lower_func`] through a [`func::lower::TargetLower`]
//! (`x64`, `a64`) written once over the emitter traits of `jaic-asm`, so the same lowering
//! produces assembly text (for tests) and machine code. [`emit_text`] writes the text for x86-64
//! System V, arm64 and wasm. [`emit_objects`] compiles x86-64, arm64 and wasm through the binary
//! encoders and the object writers, with unwind tables and debug information.
//!
//! `direct` writes the unoptimized builds that name no code generator; an optimized build uses it
//! by name only. It is never the fallback of another backend. A build `-backend direct`
//! cannot write fails and names the first thing it refuses
//! (see Refusals):
//!
//! ```text
//! error[cli-failure]: direct does not support `cpuid`, an x86-64 instruction, on aarch64-linux (arm64), in 'main'
//! ```
//! ## Fallback
//!
//! Every reason to leave a build to another code generator is a [`Rule`], found by
//! [`check_build`] from the options, the target and the program before any code is made. What
//! fails after that ([`emit_checked`]) is a fault and stops the build. When `direct` is only the
//! default of a build (an unoptimized one that names none), a rule does
//! not fail it: the program is whole, LLVM writes the whole build, and the backend line says
//! `llvm ... (fallback: direct does not support ...)`. The table is in
//! docs/tools/build-profiles.md; `tests/rules.rs` has a build for each rule, and
//! `as_the_default_*` in `crates/jaic-cli/tests/direct_backend.rs` see LLVM write them.
//!
//! ## The crates
//!
//! | Crate | What it holds |
//! | --- | --- |
//! | `jaic-object` | `ObjectSink`, the symbol, section and relocation types, the ELF, Mach-O, COFF and wasm writers (`create`), the unwind-table writers (`unwind_writer`, from one `FrameDesc` per function), and `text::AsmSink`, which writes assembly text for tests. |
//! | `jaic-asm` | `CodeBuf` (bytes, labels, patching), the `Code` supertrait, the `x64::Emit` and `a64::Emit` traits with their operand types, the binary encoders `x64::Asm` and `a64::Asm`, and `Text` for both. |
//! | `jaic-codeview` | `CodeView` records from the same function descriptions DWARF uses. |
//! | `jaic-direct` | `check` (what is refused, found before anything is released), `units` (tasks, one arena per task), `symbols`, `data`, `reg`, `func/*` (analysis, frame, the two allocators, calls, null checks, the lowering loop), `abi/*` (System V, Microsoft x64, AAPCS64 with its Apple and Windows variants, wasm), `x64/`, `a64/` and `wasm/` (the lowerings), `debug/` (the DWARF and `CodeView` writers). |
//!
//! Lowering is generic over the emitter, so the same code writes text (tests) and bytes (product).
//! Which instruction an operation is (integer, float, compare, math function, conversion, lanes
//! of a vector, atomic access) is one table per target, `x64/select.rs` and `a64/select.rs`. An
//! entry that is not one instruction is a named outcome there, which the code beside it writes
//! out.
//! Lowering and encoding run in parallel over runs of functions (`units`), and the object is the same
//! whatever the number of threads.
//!
//! ## Function cache
//!
//! A build with a cache folder (`-cache`, or `jacket`'s) keeps each x86-64 and arm64 function's
//! code and lowers only what changed (`cache.rs`, which says what a key holds). The object is the
//! one a build that lowers everything writes (`tests/function_cache.rs`). wasm and assembly text
//! are lowered every time.
//!
//! ## Targets
//!
//! x86-64 and arm64: Linux (System V, AAPCS64), macOS, Windows (Microsoft x64, arm64 Windows),
//! Android. wasm32 and wasm64 (WASI) through the wasm writer. Baseline CPU only: SSE2 on x86-64,
//! NEON on arm64, no SIMD on wasm (`#asm` blocks are written as they are); `-cpu` and the build's
//! target features are refused. A procedure's own `#target_features` turns on the SHA
//! instructions, on x86-64 AVX2 for its 32-byte vector operations, byte lookups and byte masks,
//! and on wasm `simd128` for all of them. Everything that runs here is run: x86-64 natively, arm64
//! under `qemu-aarch64`, wasm under Node (`tools/wasi_run.ts`); Windows and macOS objects are read back with LLVM's tools and
//! handed over to a real machine.
//!
//! ## The allocator
//!
//! `func/alloc.rs` (`Greedy`) is greedy and block-local: a value used in another block is stored to its
//! home at its definition, everything else lives in registers within its block, and constants, slot
//! and symbol addresses, constant offsets and a compare whose only use is its branch are absorbed by
//! their uses. Only caller-saved registers are allocated, so no function saves a callee-saved register
//! and every prologue is the same. The moves it asks a target for (`Moves`) may come between the
//! target's own instructions, so they never touch the target's scratch registers. The reference
//! allocator (`func/reference.rs`) keeps every value in an 8-byte home and loads it for each use; it is
//! slow by design; it is the second allocator the tests compare against (`emit_text_with`, `Via::TextAsmReference`).
//!
//! A register handed to an instruction is held until the instruction ends, so a call holds its
//! argument registers. On arm64 everything else a call passes goes through scratch registers
//! (`copy_source`, `piece_source`: copies and aggregate pieces), so any number of arguments fits. On
//! x86-64 an aggregate passed in pieces still holds a register for its address.
//!
//! ## How a part is tested
//!
//! - **Encoders and writers** are checked against another tool: assemble the same instructions with
//!   the C driver's assembler or read the object back with the `object` crate, as
//!   `crates/jaic-object/tests/asm_sink.rs` does for `AsmSink`.
//! - **Lowering** is tested with hand-built `ir::Program`s through
//!   `test_support::direct::same_as_interp(Input::Program(p), target, Via::TextAsm)`: the program
//!   is built with `ir::Builder`, its entry function is exported as `jaic_main`, and the native result
//!   is compared with the interpreter's. `crates/jaic-direct/tests/slice.rs` has the pattern.
//! - **The allocator** is tested on hand-built and random functions with a recording `Moves` whose
//!   record a checker executes symbolically (`crates/jaic-direct/tests/allocator.rs`, the
//!   `direct_alloc` fuzz target), and both allocators run the x86-64 and arm64 lowering tests against
//!   the interpreter. `crates/jaic-direct/tests/codegen_cost.rs` builds a synthetic program for
//!   counting code generation instructions with callgrind.
//! - **Targets this host cannot run** use `test_support::direct::build` and read-back checks; their run
//!   tests are the same functions on a host that can. A missing tool is an `Err` with the install
//!   command, never a skip. Runners: native; arm64 Linux from an x86-64 Linux host through `qemu-aarch64 -L /usr/aarch64-linux-gnu`, linked with `aarch64-linux-gnu-gcc` (Debian: `qemu-user gcc-aarch64-linux-gnu libc6-dev-arm64-cross`; a missing piece is an error with that hint, never a fall back); `tools/wasi_run.ts` (Node) for wasm. A test that runs x86-64 or arm64 Linux output is ignored on a host that cannot run it (`cfg_attr(..., ignore = "...")`, shown as skipped; `--run-ignored all` forces it, and `run` then says which host it needs). LLVM tools (`clang`, `wasm-ld`) are found the way `jaic` finds them, and a missing one is an error with the install command, and assembly text is assembled with an explicit `--target`.
//! - `Via::Objects` is the product path (binary encoders and object writers); `same_as_interp` runs a
//!   hand-built program through the text path and through it. Whole Jai programs run through
//!   `crates/jaic-direct/tests/{x64,a64,wasm}_programs.rs` (a sample, and an ignored test over every
//!   corpus, regression and semantics program) against LLVM's build, and
//!   `tools/differential/jaic_diff.py --backends native,native-direct` compares outputs.
//!
//! Every refusal test names the construct: `direct does not support Bin(Mul), in 'main'`.
//!
//! ## x86-64 targets
//!
//! x86-64 is compiled for Linux, Android, macOS and Windows (MSVC). What they need beyond the System
//! V or Microsoft convention:
//!
//! - **Android** is Linux's code: ELF, calls through the PLT, `Runtime_Support` for 128-bit
//!   division and float conversions (the NDK's runtime routines are not used, as with LLVM). Its C
//!   `long double` is binary128, classed SSE and SSEUP (psABI 3.2.3): one by value, alone or as a
//!   struct's only member, travels in one `xmm` register each way, as Clang passes it.
//!   `corpus_runs_natively_for_android_with_direct` and `c_long_double_on_x86_64_android` (ignored:
//!   they need the NDK, `ANDROID_NDK_HOME`) link statically against bionic and run on Linux.
//! - **macOS** objects record the deployment target LLVM's do (`MACOSX_DEPLOYMENT_TARGET`, else
//!   11.0); calls are `X86_64_RELOC_BRANCH`, so they reach a dylib's functions through stubs.
//! - **Windows** has no `__divti3` family: sema calls `Runtime_Support`'s soft procedures for
//!   128-bit division, remainder and float conversions there (`jaic::sema::wide`), so the lowering
//!   only meets the intrinsic in a build without `Runtime_Support`, and refuses it by name.
//! - **`@Module_Asm`** text has no assembler in `direct`: `jaic` assembles it with LLVM's, the one
//!   `-backend llvm` parses it with, into an object of its own beside direct's
//!   (`module_assembly_links_beside_the_direct_objects`).
//! - **Android on arm64** is arm64 Linux's code too. Nothing here uses `x18`, which Android keeps
//!   for itself. `corpus_runs_natively_for_arm64_android_with_direct` (ignored: the NDK and
//!   `qemu-aarch64`) links statically against bionic and runs under qemu.
//! - 32-bit x86 and other CPUs have no lowering and are refused by name. A freestanding x86-64
//!   target does not exist in jaic (only aarch64, Cortex-M and AVR are freestanding).
//!
//! ## Windows and macOS objects
//!
//! Neither runs on a Linux host, so `crates/jaic-cli/tests/native/direct_foreign_objects.rs` reads
//! them back: every corpus program is built for `x86_64-pc-windows-msvc` and `x86_64-apple-darwin`
//! through the binary path and through assembly text that clang's assembler (llvm-mc) turns into an
//! object. llvm-objdump decodes every instruction and the instruction streams must be equal
//! (branch targets and rip displacements aside: llvm-mc relaxes branches); the relocations against
//! undefined symbols must be llvm-mc's, and every relocation kind one the linker takes; the Windows
//! object links with `lld-link` against an import library made from its undefined symbols, with a
//! thunk per imported function and, for every function, unwind codes that are its prologue as
//! llvm-objdump decodes it; the macOS object links with `ld64.lld`, and every function's compact
//! unwind entry is an `rbp` frame over a `push rbp; mov rbp, rsp` prologue.
//!
//! On a real machine, one command runs what cannot run here:
//!
//! ```sh
//! python3 tools/dev/direct_handover.py
//! ```
//! On a Mac it runs `macho_links`, on Windows `coff_links` (with the ignored tests). Then it builds
//! every corpus program the interpreter passes with `-backend direct`, runs it and compares it with
//! the manifest: on a Mac for `aarch64-apple-darwin` (Apple silicon) and `x86_64-apple-darwin` (under
//! Rosetta 2 there: `softwareupdate --install-rosetta`), on Windows for `x86_64-pc-windows-msvc`
//! (emulated on arm64). It prints a line per step and a pass/fail summary, and exits 1 when
//! something failed. Windows can keep a program's file open for a moment after the program exits
//! (on arm64 the x86-64 emulator's cache service reads it; an antivirus scan does the same), so the
//! programs' folder is removed with retries, each printed as a `NOTE`; a folder still in use
//! after the last one is left, with a `WARNING` naming it.
//!
//! jaic is built the way CI builds it on that OS. On Windows that is
//! `--no-default-features --features static-llvm` for the host's MSVC target, with
//! `-C target-feature=+crt-static` added to `CARGO_TARGET_<TRIPLE>_RUSTFLAGS` (or to `RUSTFLAGS`
//! when that is set): the official LLVM release is built against the static C runtime, and jaic's
//! default features fail to link against it (`.github/actions/setup-windows`). On macOS it uses the
//! default features. `--llvm dynamic` or `--llvm static` overrides the choice, for example for an
//! LLVM built with the dynamic C runtime.
//!
//! ## The rest of the plumbing
//!
//! - `-backend direct` in `jaic-cli-args` and `jaic-cli`; `Backend::Direct` in `jacket-config`;
//!   `Build_Backend.DIRECT` in `stdlib/internal/build-settings/module.jai`, which
//!   `Extensions/Build_Profile` re-exports as `Settings.Build_Backend`.
//! - `--backend direct` in `tools/differential/jaic_sweep.py` and `direct` in `tools/bench`'s
//!   `--backends`.
//!
//! ## Refusals
//!
//! A build `direct` cannot write is refused before any object is written, naming the construct
//! (`direct does not support ..., in 'name'`); each refusal below has a test that names it.
//!
//! - **x86-64:** 128-bit division, remainder and float conversions without `Runtime_Support` on an OS
//!   other than Linux or macOS; `@Module_Asm` when `jaic-direct` is used alone (the driver
//!   assembles it with LLVM's assembler); other CPUs.
//! - **arm64:** x86 `#asm` blocks (sema refuses them first, for every backend) and Windows 128-bit
//!   division and conversions in hand-built IR (sema calls `Runtime_Support` for them there). The
//!   cycle counter reads the virtual counter after an `isb`; the portable `Pause` is `yield`.
//! - **wasm:** fibers, the cycle counter (jaic's LLVM path refuses it too), `#asm` blocks,
//!   128-bit division, remainder, product checks and float conversions in hand-built IR (the compiler
//!   writes them as Jai code on wasm), and `llvm.*` names outside the known set.
//! - **Everywhere:** `-cpu` and target features (baseline CPU only), and 32-bit targets.
//!
//! Where another backend disagrees with `direct` and `direct` is right, the disagreement is a
//! named test with a minimal repro: binary128 `0 / 0` gives the Arm default NaN
//! under `direct` and a different NaN under LLVM's libgcc routine
//! (`quad_nan_of_zero_by_zero_is_the_arm_default_nan`); wasm64's assembler type-checks a 64-bit
//! `call_indirect` index against a 32-bit table (llvm/llvm-project#242985), so wasm64 text is assembled
//! with `-Wa,--no-type-check`.
use std::path::{Path, PathBuf};

use jaic::ir::{Capabilities, Program};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_native::Options;
use jaic_native::stages::{self, Stage};

pub mod a64;
pub mod abi;
mod cache;
pub mod check;
pub mod data;
pub mod debug;
pub mod func;
pub mod reg;
mod select;
pub mod symbols;
pub mod units;
pub mod wasm;
pub mod x64;

pub use check::Rule;

/// Why this backend wrote no object.
#[derive(Debug)]
pub enum Error {
    /// The build uses something this backend does not compile; another backend can build it.
    Unsupported {
        /// Which of the documented rules this is.
        rule: Rule,
        /// What, as in "does not support {what}".
        what: String,
        /// Where, as in "in 'main'".
        place: Option<String>,
    },
    /// Anything else: an I/O error, a missing object writer, or a fault in this backend.
    Failed(String),
}

impl Error {
    /// The error said to happen at `place`, unless it already names one.
    #[must_use]
    pub fn at(self, place: impl FnOnce() -> String) -> Error {
        match self {
            Error::Unsupported {
                rule,
                what,
                place: None,
            } => Error::Unsupported {
                rule,
                what,
                place: Some(place()),
            },
            Error::Failed(message) => Error::Failed(format!("{}: {message}", place())),
            other @ Error::Unsupported {
                ..
            } => other,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unsupported {
                what,
                place: None,
                ..
            } => write!(f, "direct does not support {what}"),
            Error::Unsupported {
                what,
                place: Some(place),
                ..
            } => write!(f, "direct does not support {what}, {place}"),
            Error::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {
}

impl From<jaic_object::ObjectError> for Error {
    fn from(e: jaic_object::ObjectError) -> Error {
        Error::Failed(e.to_string())
    }
}

impl From<jaic_asm::AsmError> for Error {
    fn from(e: jaic_asm::AsmError) -> Error {
        Error::Failed(e.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Failed(e.to_string())
    }
}

/// What the lowering compiles itself: halves and soft routines for the rest, no x87
/// arithmetic, and x87 `long double` results in `st(0)` (System V's one x87 aggregate shape).
pub const CAPABILITIES: Capabilities = Capabilities {
    int128: false,
    int128_routines: true,
    inline_calls: true,
    float16: false,
    float128: false,
    x87: false,
    vectors: jaic::ir::VectorOps::None,
};

/// For the fuzz targets: the reader of the function cache's entries, which come from disk.
#[doc(hidden)]
pub fn check_cache_bytes(bytes: &[u8]) {
    cache::check_entry_bytes(bytes);
}

/// Whether a lowering exists for `target`: x86-64 and arm64 on Linux, Android, macOS and Windows, and
/// wasm32 and wasm64. These are the targets `check` scans for.
///
/// ```
/// use jaic::target::{Target, TargetCpu, TargetOs};
///
/// assert!(jaic_direct::supports(Target::new(
///     TargetOs::Windows,
///     TargetCpu::X64
/// )));
/// assert!(!jaic_direct::supports(Target::new(
///     TargetOs::IOS,
///     TargetCpu::Arm64
/// )));
/// ```
pub fn supports(target: Target) -> bool {
    match target.cpu {
        TargetCpu::X64 => matches!(
            target.os,
            TargetOs::Linux | TargetOs::Android | TargetOs::MacOS | TargetOs::Windows
        ),
        TargetCpu::Arm64 => matches!(
            target.os,
            TargetOs::Linux | TargetOs::Android | TargetOs::MacOS | TargetOs::Windows
        ),
        TargetCpu::Wasm => true,
        _ => false,
    }
}

fn target_of(options: &Options) -> Target {
    options.target.unwrap_or_else(Target::host)
}

fn object_spec(target: Target, options: &Options) -> Result<jaic_object::ObjectSpec, Error> {
    use jaic_object::{Format, Machine, ObjectSpec};

    let (format, machine) = match (target.cpu, target.os) {
        (TargetCpu::X64, TargetOs::Windows) => (Format::Coff, Machine::X64),
        (TargetCpu::X64, TargetOs::MacOS) => (Format::MachO, Machine::X64),
        (TargetCpu::X64, _) => (Format::Elf, Machine::X64),
        (TargetCpu::Arm64, TargetOs::Windows) => (Format::Coff, Machine::A64),
        (TargetCpu::Arm64, TargetOs::MacOS) => (Format::MachO, Machine::A64),
        (TargetCpu::Arm64, _) => (Format::Elf, Machine::A64),
        (TargetCpu::Wasm, _) if target.memory32 => (Format::Wasm, Machine::Wasm32),
        (TargetCpu::Wasm, _) => (Format::Wasm, Machine::Wasm64),
        _ => {
            return Err(check::unsupported(
                check::Rule::Target,
                format!("the {:?} target", target.cpu),
            ));
        }
    };

    // The build version LLVM's objects record: `-macos_version`, `MACOSX_DEPLOYMENT_TARGET`, else
    // 11.0. Without it Apple's linker warns that it assumes macOS.
    let macos_min = (format == Format::MachO).then(|| {
        let version =
            jaic_native::macos_deployment_target(options.codegen.macos_version.as_deref());
        let mut parts = version.split('.').map(|p| p.parse::<u16>().unwrap_or(0));

        (parts.next().unwrap_or(11), parts.next().unwrap_or(0))
    });

    Ok(ObjectSpec {
        format,
        machine,
        macos_min,
        function_sections: options.codegen.function_sections == Some(true),
    })
}

/// [`prepare`], keeping in `program` which foreign symbols it references when the check
/// found that out, so no later walk asks again.
fn prepare_mut(program: &mut Program, options: &Options) -> Result<Target, Error> {
    check::check_options(options)?;

    let target = target_of(options);

    if let Some(used) = check::scan_finding(program, target, &CAPABILITIES)? {
        program.released_references = Some(used);
    }

    Ok(target)
}

/// Everything before code is made: the options and the program are checked, so `program` is
/// whole for another backend when this one refuses.
fn prepare(program: &Program, options: &Options) -> Result<Target, Error> {
    check::check_options(options)?;

    let target = target_of(options);

    check::scan(program, target, &CAPABILITIES)?;
    Ok(target)
}

/// Compiles `program` to assembly text at `path`, through `Text` and `AsmSink`: x86-64 System V,
/// arm64, or wasm (see [`wasm::emit_text`]). For tests: the C driver assembles and links it.
///
/// # Errors
/// [`Error::Unsupported`] before anything is released when the build needs what this backend
/// does not compile; `program` is then whole, for another backend.
pub fn emit_text(program: &mut Program, options: &Options, path: &Path) -> Result<(), Error> {
    emit_text_with(program, options, path, func::alloc::Choice::Greedy)
}

/// [`emit_text`] on the register allocator `allocator`: tests compare the reference allocator's
/// programs with the real one's.
///
/// # Errors
/// As [`emit_text`].
pub fn emit_text_with(
    program: &mut Program,
    options: &Options,
    path: &Path,
    allocator: func::alloc::Choice,
) -> Result<(), Error> {
    let target = prepare_mut(program, options)?;
    let spec = object_spec(target, options)?;

    if target.cpu == TargetCpu::Wasm {
        return wasm::emit_text(program, target, spec, CAPABILITIES, path);
    }

    let text = compile_text(program, target, spec, allocator)?;

    std::fs::write(path, text)?;
    Ok(())
}

/// The x86-64 or arm64 assembly text of `program`, already checked for `target`.
fn compile_text(
    program: &mut Program,
    target: Target,
    spec: jaic_object::ObjectSpec,
    allocator: func::alloc::Choice,
) -> Result<String, Error> {
    let names = symbols::NameTable::of(program);
    let mut sink = jaic_object::text::AsmSink::new(spec);

    lower_into(program, &names, target, &mut sink, allocator, None)?;
    Ok(sink.text())
}

/// What only the binary path does.
struct Binary<'p> {
    /// The producer of the debug information, when the build has it.
    debug_info: Option<&'p str>,
    /// Where compiled functions are kept between builds.
    store: Option<jaic_native::CodeStore>,
}

/// Lowers `program` (already checked for the x86-64 or arm64 `target`) into `sink`: the symbols,
/// the data, then every function through the text emitters or, with `binary`, the binary
/// encoders. Returns the frame of each function, with its unwind rows where they were made.
fn lower_into<'a>(
    program: &mut Program,
    names: &'a symbols::NameTable,
    target: Target,
    sink: &mut dyn jaic_object::ObjectSink<'a>,
    allocator: func::alloc::Choice,
    binary: Option<Binary<'_>>,
) -> Result<Vec<jaic_object::FrameRows>, Error> {
    // Calls look signatures up after the bodies are taken: keep each one.
    for (i, f) in program.funcs.iter().enumerate() {
        if let (Some(f), Some(slot)) = (f, program.reserved_sigs.get_mut(i))
            && slot.is_none()
        {
            *slot = Some(f.sig.clone());
        }
    }

    let symbols = stages::time(Stage::Unit, || {
        symbols::Symbols::declare(sink, program, names, target)
    });
    let arch = target.arch().expect("`prepare` checked the architecture");
    let debug_info = binary.as_ref().and_then(|b| b.debug_info);
    let is_binary = binary.is_some();
    // Made while the program still has its functions and globals, which its keys name.
    let cache = binary.and_then(|b| b.store).map(|store| {
        cache::CodeCache::new(
            store,
            program,
            &symbols,
            target,
            allocator,
            debug_info.is_some(),
        )
    });
    let funcs = program.take_funcs();
    let units = units::plan_units(&funcs, &program.func_keys);
    // Only the binary path writes debug information.
    let mut writer = match debug_info {
        Some(producer) => Some(debug::debug_writer(target, producer)?),
        None => None,
    };
    // Whether each global is visible outside the object, read before the globals are freed.
    let external: Vec<bool> = program.globals.iter().map(|g| g.export.is_some()).collect();

    data::define_data(sink, program, &symbols)?;

    if is_binary && sink.spec().format == jaic_object::Format::Coff {
        data::define_exports(sink, &target.dll_exports(&funcs, &program.globals, false));
    }

    program.release_globals();

    let bodies: Vec<std::sync::Mutex<Option<jaic::ir::Func>>> =
        funcs.into_iter().map(std::sync::Mutex::new).collect();
    let env = func::lower::Env {
        program: &*program,
        symbols: &symbols,
        conv: abi::call_conv(arch, target.is_apple()),
        arch,
        target,
        allocator,
        plans: func::lower::PlanCache::default(),
        debug: writer.is_some(),
        cache: cache.as_ref(),
    };

    let frames = if is_binary {
        units::compile_bin(&env, &bodies, &units, CAPABILITIES, sink, writer.as_mut())?
    } else if target.cpu == TargetCpu::Arm64 {
        units::compile_a64_text(&env, &bodies, &units, CAPABILITIES, sink)?
    } else {
        units::compile_x64_text(&env, &bodies, &units, CAPABILITIES, sink)?
    };

    // Only now is it known which files' checks were lowered.
    data::define_file_names(sink, env.program, &symbols);

    if let Some(writer) = writer {
        // The debug information reads each function's name, file and variables.
        program.restore_funcs(
            bodies
                .into_iter()
                .map(|b| {
                    b.into_inner()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                })
                .collect(),
        );
        writer
            .finish(
                program,
                &|g| {
                    let have = external.get(g.0 as usize)?;

                    Some((symbols.global(g), *have))
                },
                sink,
            )
            .map_err(Error::Failed)?;
    }

    Ok(frames)
}

/// Compiles `program` (already checked for the x86-64 or arm64 `target`) to the object `path`
/// through the binary encoders and the object writer of `spec`, with its unwind tables.
fn compile_binary(
    program: &mut Program,
    target: Target,
    spec: jaic_object::ObjectSpec,
    path: &Path,
    scratch: &Path,
    options: &Options,
) -> Result<(), Error> {
    std::fs::create_dir_all(scratch)?;

    let names = symbols::NameTable::of(program);
    let unwind = jaic_object::unwind_writer(&spec)?;
    let mut sink = jaic_object::create(spec, scratch)?;
    let frames = lower_into(
        program,
        &names,
        target,
        &mut *sink,
        func::alloc::Choice::Greedy,
        Some(Binary {
            debug_info: options.debug_info.then_some(PRODUCER),
            store: options.code_store.clone(),
        }),
    )?;

    if let Some(mut unwind) = unwind {
        for rows in frames {
            unwind.add_rows(rows);
        }

        unwind.finish(&mut *sink)?;
    }

    stages::time(Stage::Unit, || sink.finish(path))?;
    Ok(())
}

/// The `DW_AT_producer` of the debug information.
const PRODUCER: &str = "jaic (direct)";

/// The environment variable (`jacket_config::env::DIRECT_ASSEMBLER`) that makes
/// [`emit_objects`] write assembly text and assemble it with the C compiler it names (`cc`):
/// the test seam that runs whole Jai programs through the lowering until the binary encoders
/// land.
pub const ASSEMBLER_VAR: &str = jacket_config::env::DIRECT_ASSEMBLER.name;

/// Assembles `text` into the object `path` with `cc`.
fn assemble(cc: &str, text: &str, path: &Path) -> Result<(), Error> {
    let source = path.with_extension("s");

    std::fs::write(&source, text)?;

    let out = std::process::Command::new(cc)
        .arg("-c")
        .arg(&source)
        .arg("-o")
        .arg(path)
        .output()
        .map_err(|e| Error::Failed(format!("{cc}: {e}")))?;

    if !out.status.success() {
        return Err(Error::Failed(format!(
            "{cc} could not assemble {}: {}",
            source.display(),
            String::from_utf8_lossy(&out.stderr)
        )));
    }

    Ok(())
}

/// The binary wasm function bodies of `program` (see [`wasm::emit_bodies`]): the binary path
/// before a wasm object writer exists, for tests.
///
/// # Errors
/// What [`emit_text`] refuses; a target that is not wasm.
pub fn emit_wasm_bodies(program: &Program, options: &Options) -> Result<Vec<wasm::Body>, Error> {
    let target = prepare(program, options)?;

    if target.cpu != TargetCpu::Wasm {
        return Err(Error::Failed("binary bodies are for wasm targets".into()));
    }

    wasm::emit_bodies(program, target, object_spec(target, options)?, CAPABILITIES)
}

/// A build the checks passed: what [`emit_checked`] writes. Every refusal has been made by
/// then, so nothing after it sends the build to another code generator.
#[derive(Debug)]
pub struct Checked {
    target: Target,
}

/// Decides, from the options, the target and the program and before any code is made, whether
/// this backend writes the build.
///
/// # Errors
/// [`Error::Unsupported`] naming the [`Rule`]; `program` is then whole, for another backend.
pub fn check_build(program: &mut Program, options: &Options) -> Result<Checked, Error> {
    let target = prepare_mut(program, options)?;

    Ok(Checked {
        target,
    })
}

/// [`check_build`] and [`emit_checked`].
///
/// # Errors
/// Theirs.
pub fn emit_objects(
    program: &mut Program,
    options: &Options,
    path: &Path,
) -> Result<Vec<PathBuf>, Error> {
    let checked = check_build(program, options)?;

    emit_checked(program, &checked, options, path)
}

/// Compiles `program` to object files and returns their paths.
///
/// # Errors
/// [`Error::Failed`]: a fault here stops the build. It is never [`Error::Unsupported`], since
/// bodies may be released by the time it is found.
pub fn emit_checked(
    program: &mut Program,
    checked: &Checked,
    options: &Options,
    path: &Path,
) -> Result<Vec<PathBuf>, Error> {
    write_objects(program, checked.target, options, path).map_err(|e| match e {
        Error::Unsupported {
            ..
        } => Error::Failed(format!(
            "{e}, found after code generation began (a fault in jaic)"
        )),
        failed @ Error::Failed(_) => failed,
    })
}

fn write_objects(
    program: &mut Program,
    target: Target,
    options: &Options,
    path: &Path,
) -> Result<Vec<PathBuf>, Error> {
    if let Some(cc) = jacket_config::env::DIRECT_ASSEMBLER.get() {
        let spec = object_spec(target, options)?;

        if target.cpu == TargetCpu::Wasm {
            // wasm needs no assembler: its encoder and object writer exist.
            with_scratch(path, |scratch| {
                wasm::emit_object(
                    program,
                    target,
                    spec,
                    CAPABILITIES,
                    path,
                    scratch,
                    options.debug_info.then_some(PRODUCER),
                )
            })?;

            return Ok(vec![path.to_path_buf()]);
        }

        let text = compile_text(program, target, spec, func::alloc::Choice::Greedy)?;

        assemble(&cc, &text, path)?;

        return Ok(vec![path.to_path_buf()]);
    }

    let spec = object_spec(target, options)?;

    with_scratch(path, |scratch| {
        if target.cpu == TargetCpu::Wasm {
            wasm::emit_object(
                program,
                target,
                spec,
                CAPABILITIES,
                path,
                scratch,
                options.debug_info.then_some(PRODUCER),
            )
        } else {
            compile_binary(program, target, spec, path, scratch, options)
        }
    })?;

    Ok(vec![path.to_path_buf()])
}

/// Runs `write` with the directory the object writer spools section bytes in (`path` with the
/// extension `scratch`), and removes the directory afterwards, whether or not `write` worked.
fn with_scratch(path: &Path, write: impl FnOnce(&Path) -> Result<(), Error>) -> Result<(), Error> {
    let scratch = path.with_extension("scratch");
    let written = write(&scratch);
    let removed = match std::fs::remove_dir_all(&scratch) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::from(e)),
        _ => Ok(()),
    };

    written.and(removed)
}
