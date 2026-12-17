//! TPDE compiling jaic IR directly (`-backend tpde`, `docs/maintainers/native/tpde-backend.md`).
//!
//! [`emit_objects`] flattens an `ir::Program` into the arrays of [`tpde_sys::jai::Module`]: every
//! semantic expansion happens here (implicit width changes, division and shift rules, null and
//! bounds checks, memory results, intrinsics as calls), so the C++ side maps each instruction to
//! one TPDE encoder. A construct it cannot compile is an [`Error::Unsupported`] naming it; the
//! driver never builds with another backend instead.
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
