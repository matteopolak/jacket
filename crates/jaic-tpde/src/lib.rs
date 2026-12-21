//! TPDE compiling jaic IR directly (`-backend tpde`, `crates/jaic-tpde/src/lib.rs`).
//!
//! [`emit_objects`] flattens an `ir::Program` into the arrays of [`tpde_sys::jai::Module`]: every
//! semantic expansion happens here (implicit width changes, division and shift rules, null and
//! bounds checks, memory results, intrinsics as calls), so the C++ side maps each instruction to
//! one TPDE encoder. A construct it cannot compile is an [`Error::Unsupported`] naming it; the
//! driver never builds with another backend instead.
//!
//! `-backend tpde` has [TPDE](https://github.com/tpde2/tpde) compile jaic's IR to machine code in one pass, with no LLVM module in between. It writes unoptimized x86-64 Linux builds when asked for by name. A build it cannot write fails; it is never handed to LLVM or Cranelift.
//!
//! ```sh
//! jaic main.jai -backend tpde
//! ```
//! What to expect:
//!
//! - **Fast code generation.** On `gen-60k` the codegen stage takes 30 ms against 75 ms for Cranelift and 217 ms for LLVM (speed). Its programs run a little faster than LLVM's `-O0` ones.
//! - **Line tables, no variables.** With debug information on (the `-O0` default), the build has line tables and one `DW_TAG_subprogram` per procedure, so gdb and lldb break by `file:line`, step and show backtraces. Variables, lexical blocks and types are not described.
//! - **x86-64 Linux, unoptimized only.** Other targets and optimized builds use Cranelift or LLVM (Cranelift backend, LLVM backend), and without `-backend tpde` so do unoptimized x86-64 Linux ones.
//!
//! ## Getting it
//!
//! **Release builds for Linux x86-64 include TPDE**: the archive, the Homebrew formula and `install.sh` on Linux. A jaic built for any other target has no TPDE compiler, and `-backend tpde` fails with a message saying so.
//!
//! From source, build `jaic-cli` with `--features tpde`. On x86-64 Linux it builds TPDE's C++ with `crates/tpde-sys`:
//!
//! - The build needs `cmake`, Python 3 and the `clang` and `clang++` of the LLVM install the build finds through `LLVM_SYS_<major><minor>_PREFIX` (or `llvm-config` on `PATH`). TPDE's instruction encoders are generated from a C template compiled to LLVM bitcode, and that clang must read and write the same LLVM version as the install's libraries. Nothing of LLVM is linked into TPDE, and a release `jaic` that opens its LLVM backend as a library (`lazy-llvm`) still starts without loading LLVM.
//! - On other targets the feature builds nothing.
//! - Without the feature, `-backend tpde` fails with `this jaic was built without TPDE`.
//! - Release archives get it from `build_pgo.py --tpde` (releases).
//!
//! `tpde-sys/vendor/` holds the parts of TPDE and its submodules (fadec, disarm, spdlog) that the build uses, at the commits in `vendor/SOURCE.txt`, and `tools/native_libs/vendor_tpde.py` refreshes it and applies `tpde-sys/patches/`. Of TPDE's LLVM front end only the C template for the encoders is kept.
//!
//! ## How objects are written
//!
//! - **`crates/tpde-sys`** holds the C++ side: an adaptor over a flat form of one codegen unit (`src/jai/jai_tpde.h`), the x86-64 compiler over TPDE's `CompilerX64` (`src/jai/JaiCompilerX64.cpp`) with the encoders `tpde-encodegen` derives from the template, and the Rust view of the flat module (`src/jai.rs`). It reads no LLVM IR. One C entry point compiles a unit to an ELF object in memory, and TPDE's log messages become the error text.
//! - **`crates/jaic-tpde`** checks the build, names the symbols, and lowers each function of an `ir::Program` to the flat module: the semantics of jaic's IR (implicit width changes, division and shift rules, null and bounds checks, memory results, intrinsics as calls) are spelled out there, so the C++ side maps each instruction to one TPDE encoder or a short sequence. `Lower`, `Emit` and `Unit` in `-timings_raw` are its stages.
//! - **Codegen units.** The program's functions are shared among units, the largest first to the unit with the least work, one unit per 10,000 IR instructions and at most two per thread (`-codegen_units` sets the number, `-no_split` makes one). Each unit lowers, compiles and writes its own object on jaic's thread pool with its own TPDE compiler; unit 0 also defines the data. A unit's object declares only the symbols it refers to, and only the internal functions and globals another unit uses become global and hidden (`crates/jaic-tpde/src/units.rs`).
//! - **Calls** use the C convention on x86-64 System V for both Jai and C procedures. By-value C aggregates and `long double`s are classified by `jaic::abi` and passed as register pieces, TPDE's `byval` copies or a hidden result pointer, with `st(0)` for an x87 result (`lower/c_abi.rs`). A procedure with more than two integer or two floating-point results returns the rest through a hidden first pointer.
//! - **Wide numbers.** TPDE declares what it lowers itself (`jaic_tpde::CAPABILITIES`): no 128-bit instructions, no `float16` or `float128`. `jaic::ir::legalize_func` rewrites each function's `s128` and `u128` operations that 64-bit halves express (addition, subtraction, the bitwise operations, negation, comparisons, the overflow checks of addition and subtraction, conversions to and from 64-bit integers) as the function is lowered (the program is never copied whole), and the system runtime's `__multi3` family does the rest (`lower/wide_int.rs`). x87 `long double` arithmetic, comparisons and the `float32`, `float64` and `s64` conversions are machine-code helpers, and the other conversions call the runtime's 128-bit routines (`lower/x87.rs`). `float128` and `float16` operations are calls into `Runtime_Support`'s own routines (`stdlib/internal/soft-numbers`): the compiler instantiates the ones the program needs once the backend is known (`prepare_compiled_output_for`), and `legalize_func` replaces each operation with the call.
//! - **Machine instructions.** `cpuid`, `xgetbv`, `rdtscp`, the fences, `prefetch`, `rdrand`, `rdseed`, `syscall`, `#asm` byte lookups and fibers are encoded as bytes through helper routines (`jaic_native::machine_code`, shared with Cranelift, and `lower/machine.rs`).
//! - **Debug information.** Line tables and one `DW_TAG_subprogram` per procedure (name, `low_pc`, `high_pc`) are written by `jaic-dwarf` from where TPDE placed each function and each `Inst::Loc` (`crates/jaic-tpde/src/debug.rs`) and added to TPDE's object. TPDE does not report the frame offsets of the IR's slots yet, so variables are not described.
//!
//! ## What it does not do
//!
//! A build that needs any of these fails, naming the construct and the procedure, before an object is written:
//!
//! - targets other than x86-64 Linux, and a jaic not built for x86-64 Linux
//! - optimized builds (`-o`, `-od`, `-O1` and above), sanitizers, coverage, `-cpu` and target features, `machine_code_optimization_setting`, `-dev_o0_passes`, and writing LLVM IR or bitcode (`-emit_ir`, `output_llvm_ir`, `output_bitcode`): there is none
//! - module assembly (`@Module_Asm`) and placing a procedure or global in a section (`@Section`)
//! - the `#asm` string compares (`pcmpistri` and its kin), which Cranelift lacks too
//! - variables, lexical blocks and types in debug information
//!
//! The constructs are found as the program is compiled, and then the build fails:
//!
//! ```text
//! error[cli-failure]: tpde does not support this target: it writes ELF objects for x86-64 Linux only (target aarch64-apple-darwin)
//! ```
//! A construct TPDE cannot compile is reported with TPDE's own message after `TPDE could not compile this build:`.
//!
//! ## Speed
//!
//! The codegen stage of a TPDE build runs far fewer instructions than LLVM's or Cranelift's, and the front end, the same for all three, is most of every build. TPDE's programs and executables are about the size and speed of LLVM's `-O0` ones.
//!
//! This page quotes no seconds, since they follow the machine and its load. To see the stage breakdown, build the same generated program (`tools/bench/benchgen.py`, 10,000 and 60,000 lines) with each backend on one thread (`-threads 1`) under valgrind's cachegrind, and read the instructions and the `jaic-alloc:` counts per stage that `-timings_raw` prints (performance gate). A program's speed is its cycles under `perf stat`.
//!
//! ## Changing the backend
//!
//! - A new IR instruction or intrinsic: lower it in `crates/jaic-tpde/src/lower/` to the flat instructions, and add a compiler case in `src/jai/JaiCompilerX64.cpp` only when no existing one fits. When there is no form for it, return `unsupported(...)` naming it.
//! - A new option that changes code generation: refuse it in `check` (`crates/jaic-tpde/src/lib.rs`) with the option's name.
//! - Test on Linux x86-64 with `cargo nextest run -p jaic-cli --test native tpde` (the corpus, the compiler regressions, the C ABI fixtures, the fibers and the examples with TPDE; `tpde_refuses_what_it_cannot_build` runs on every host) and `cargo nextest run -p jaic-cli --test debug_info tpde` (line tables with `llvm-dwarfdump --verify` and gdb). CI's `tpde` job runs them on Linux x64 when `crates/tpde-sys`, `jaic-tpde`, `jaic-dwarf`, `jaic-native` or `jaic-cli` change (job selection).
//!
//! ## Crates it uses
//!
//! - TPDE (Apache-2.0 WITH LLVM-exception), with fadec (BSD-3-Clause), disarm (BSD-3-Clause) and spdlog (MIT), vendored in `crates/tpde-sys`.
//! - `jaic-dwarf` for debug information, and `jaic-native` for options and the machine-code routines it shares with Cranelift.
mod debug;
mod lower;
mod symbols;
mod units;

use std::path::{Path, PathBuf};

use jaic::ir::{Capabilities, Program};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_native::stages::{self, Stage};
use jaic_native::{OptLevel, Options};
use tpde_sys::jai;

use self::symbols::{Names, Symbols};
use self::units::Plan;

/// Whether this jaic has TPDE's compiler: it is built for x86-64 Linux only.
pub const AVAILABLE: bool = tpde_sys::jai::AVAILABLE;

/// Why this backend wrote no object.
#[derive(Debug)]
pub enum Error {
    /// The build uses something this backend does not compile.
    Unsupported {
        /// What, as in "does not support {what}".
        what: String,
        /// Where, as in "in 'main'".
        place: Option<String>,
    },
    /// Anything else: an I/O error, or a fault in this backend or in TPDE.
    Failed(String),
}

impl Error {
    /// The error said to happen at `place`, unless it already names a place.
    pub(crate) fn at(self, place: impl FnOnce() -> String) -> Error {
        match self {
            Error::Unsupported {
                what,
                place: None,
            } => Error::Unsupported {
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
            } => write!(f, "tpde does not support {what}"),
            Error::Unsupported {
                what,
                place: Some(place),
            } => write!(f, "tpde does not support {what}, {place}"),
            Error::Failed(message) => write!(f, "tpde: {message}"),
        }
    }
}

impl From<String> for Error {
    fn from(message: String) -> Error {
        Error::Failed(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Error {
        Error::Failed(message.to_string())
    }
}

pub(crate) type R<T> = Result<T, Error>;

/// An error naming something this backend does not compile.
pub(crate) fn unsupported(what: impl std::fmt::Display) -> Error {
    Error::Unsupported {
        what: what.to_string(),
        place: None,
    }
}

/// Translate `program` to ELF objects, compiling its codegen units on the thread pool: `path`,
/// then `x.1.o`, `x.2.o`... beside it ([`units::path`]). Returns the objects written.
///
/// # Errors
/// [`Error::Unsupported`] when the build needs what this backend does not compile; the error of
/// the first unit that has one.
/// What this backend lowers itself: no 128-bit instructions (the operations 64-bit halves
/// express are rewritten by `jaic::ir::legalize_func`, the rest call the C library's routines) and no
/// `float16` or `float128` arithmetic (`jaic::ir::legalize_func` calls `Runtime_Support`'s
/// routines for them); x87 `long double` is machine-code helpers
/// (`lower/x87.rs`).
pub const CAPABILITIES: Capabilities = Capabilities {
    int128: false,
    int128_routines: true,
    float16: false,
    float128: false,
    x87: true,
    x87_aggregates: true,
    quad_aggregates: false,
    string_compare: false,
};

pub fn emit_objects(program: &Program, options: &Options, path: &Path) -> R<Vec<PathBuf>> {
    let target = options.target.unwrap_or_else(Target::host);

    check(options, target)?;
    check_program(program)?;

    if let Some((func, gap)) = jaic::ir::first_gap(program, &CAPABILITIES) {
        return Err(unsupported(gap.describe()).at(|| format!("in '{func}'")));
    }

    let plan = units::plan(program, options);
    let names = Names::new(program, target, &plan)?;

    jaic::pool::units(
        plan.units as usize,
        |unit| {
            let unit = unit as u32;
            let path = units::path(path, unit);

            emit_unit(program, options, &names, &plan, unit, &path).map(|()| path)
        },
        || {},
    )
    .into_iter()
    .collect()
}

/// Lower, compile and write unit `unit` of `plan` to `path`.
fn emit_unit(
    program: &Program,
    options: &Options,
    names: &Names,
    plan: &Plan,
    unit: u32,
    path: &Path,
) -> R<()> {
    let started = std::time::Instant::now();
    let mut module = symbols::new_module();
    let mut symbols = Symbols::declare(&mut module, program, names, plan, unit)?;
    let mut debug = Vec::new();

    for (index, func) in program.funcs.iter().enumerate() {
        let Some(func) = func else {
            continue;
        };

        if plan.owner[index] != unit {
            continue;
        }

        let flat = module.funcs.len();
        let locs = lower::function(
            &mut module,
            &mut symbols,
            program,
            index,
            options.debug_info,
        )
        .map_err(|e| e.at(|| format!("in '{}'", func.display_name())))?;

        if let Some(locs) = locs {
            debug.push(debug::Lowered {
                index,
                flat,
                locs,
            });
        }
    }

    if symbols.null_fail.is_some() {
        lower::null_fail(&mut module, &mut symbols, program)?;
    }

    symbols.define_data(&mut module, program)?;
    stages::record(Stage::Lower, started, started.elapsed());

    let compiled = stages::time(Stage::Emit, || jai::compile_x64(&module))
        .map_err(|e| format!("TPDE could not compile this build:\n{e}"))?;
    let sections = if options.debug_info {
        stages::time(Stage::Unit, || {
            debug::direct_sections(program, &module, &compiled, debug)
        })?
    } else {
        Vec::new()
    };
    let object = stages::time(Stage::Emit, || compiled.finish(&sections))?;

    stages::time(Stage::Unit, || std::fs::write(path, &object)).map_err(|e| {
        format!(
            "could not write `{}`: {}",
            path.display(),
            jaic::io_reason(&e)
        )
        .into()
    })
}

/// Build options and targets this backend cannot honour: it writes unoptimized ELF objects for
/// x86-64 Linux and changes nothing about code generation.
fn check(options: &Options, target: Target) -> R<()> {
    let refuse = |what: &str| Err(unsupported(format!("{what} (target {target})")));

    if target.os != TargetOs::Linux || target.cpu != TargetCpu::X64 {
        return refuse("this target: it writes ELF objects for x86-64 Linux only");
    }

    if options.opt_level != OptLevel::O0 {
        return refuse("optimized builds (`-o`, `-O1` and above)");
    }

    if options.sanitize.any() {
        return refuse("sanitizers or coverage");
    }

    if options.cpu.is_some() || options.features.is_some() {
        return refuse("`-cpu` or target features: it writes code for the baseline CPU");
    }

    let codegen = &options.codegen;

    if options.emit_ir.is_some()
        || codegen.ir_after.is_some()
        || codegen.bitcode_after.is_some()
        || codegen.bitcode_before.is_some()
    {
        return refuse("writing LLVM IR or bitcode: there is none");
    }

    if codegen
        .machine_level
        .is_some_and(|level| level != OptLevel::O0)
    {
        return refuse("`machine_code_optimization_setting`");
    }

    if codegen.o0_passes.is_some() {
        return refuse("`-dev_o0_passes`");
    }

    Ok(())
}

/// Program-wide constructs this backend cannot compile.
fn check_program(program: &Program) -> R<()> {
    if !program.module_asm.is_empty() {
        return Err(unsupported("module assembly (`@Module_Asm`) yet"));
    }

    Ok(())
}
