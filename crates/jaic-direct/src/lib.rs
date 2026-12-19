//! `-backend direct`: jaic IR to machine code in one pass, with no code generator library.
//!
//! The pieces are laid out in `docs/maintainers/native/direct-backend-plan.md` and what exists
//! is in `docs/maintainers/native/direct-backend.md`. A function is lowered by
//! [`func::lower::lower_func`] through a [`func::lower::TargetLower`] (`x64`, `a64`) written
//! once over the emitter traits of `jaic-asm`, so the same lowering produces assembly text (for
//! tests) and machine code.
//!
//! x86-64 System V and arm64 have a lowering so far, only through the text emitters: see
//! [`emit_text`]. [`emit_objects`] refuses what the lowering refuses, then names the missing
//! object writer.
use std::path::{Path, PathBuf};

use jaic::ir::{Capabilities, Program};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_native::Options;

pub mod a64;
pub mod abi;
pub mod check;
pub mod data;
pub mod debug;
pub mod func;
pub mod reg;
pub mod symbols;
pub mod units;
pub mod wasm;
pub mod x64;

/// Why this backend wrote no object.
#[derive(Debug)]
pub enum Error {
    /// The build uses something this backend does not compile; another backend can build it.
    Unsupported {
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
            } => write!(f, "direct does not support {what}"),
            Error::Unsupported {
                what,
                place: Some(place),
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

/// What the lowering compiles itself: as TPDE's, halves and soft routines for the rest, no x87
/// arithmetic, and x87 `long double` results in `st(0)` (System V's one x87 aggregate shape).
pub const CAPABILITIES: Capabilities = Capabilities {
    int128: false,
    int128_routines: true,
    float16: false,
    float128: false,
    x87: false,
    x87_aggregates: true,
    quad_aggregates: false,
    // x86-64 compares element by element (`x64/strcmp.rs`); arm64 and wasm refuse them.
    string_compare: true,
};

/// Whether a lowering exists for `target`.
pub fn supports(target: Target) -> bool {
    (matches!(target.cpu, TargetCpu::X64 | TargetCpu::Arm64) && target.os == TargetOs::Linux)
        || target.cpu == TargetCpu::Wasm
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
        _ => return Err(check::unsupported(format!("the {:?} target", target.cpu))),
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

    lower_into(program, &names, target, &mut sink, allocator, false, None)?;
    Ok(sink.text())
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
    binary: bool,
    debug_info: Option<&str>,
) -> Result<Vec<jaic_object::FrameRows>, Error> {
    // Calls look signatures up after the bodies are taken: keep each one.
    for (i, f) in program.funcs.iter().enumerate() {
        if let (Some(f), Some(slot)) = (f, program.reserved_sigs.get_mut(i))
            && slot.is_none()
        {
            *slot = Some(f.sig.clone());
        }
    }

    let symbols = symbols::Symbols::declare(sink, program, names, target);
    let arch = target.arch().expect("`prepare` checked the architecture");
    let funcs = program.take_funcs();
    let units = units::plan_units(&funcs, &program.func_keys);
    // Only the binary path writes debug information.
    let mut writer = match debug_info.filter(|_| binary) {
        Some(producer) => Some(debug::debug_writer(target, producer)?),
        None => None,
    };
    // Whether each global is visible outside the object, read before the globals are freed.
    let external: Vec<bool> = program.globals.iter().map(|g| g.export.is_some()).collect();

    data::define_data(sink, program, &symbols)?;
    program.release_globals();

    if binary && sink.spec().format == jaic_object::Format::Coff {
        data::define_exports(sink, &funcs, target);
    }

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
    };

    let frames = if binary {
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
    debug_info: bool,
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
        true,
        debug_info.then_some(PRODUCER),
    )?;

    if let Some(mut unwind) = unwind {
        for rows in frames {
            unwind.add_rows(rows);
        }

        unwind.finish(&mut *sink)?;
    }

    sink.finish(path)?;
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

/// Compiles `program` to object files and returns their paths.
///
/// # Errors
/// [`Error::Unsupported`] before anything is released when the build needs what this backend
/// does not compile; `program` is then whole, for another backend. [`Error::Failed`] naming the
/// missing object writer or encoder until those parts land.
pub fn emit_objects(
    program: &mut Program,
    options: &Options,
    path: &Path,
) -> Result<Vec<PathBuf>, Error> {
    if let Some(cc) = jacket_config::env::DIRECT_ASSEMBLER.get() {
        let target = prepare_mut(program, options)?;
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

    let target = prepare_mut(program, options)?;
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
            compile_binary(program, target, spec, path, scratch, options.debug_info)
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
