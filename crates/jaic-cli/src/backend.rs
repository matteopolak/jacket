//! Building workspaces and the native output backend (LLVM, or Cranelift with `-backend`).
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[cfg(feature = "llvm")]
use jaic::build::OutputType;
use jaic::build::{BuildSettings, OutputBackend};
use jaic::builtin_keys::MachineCodeOptimization;
#[cfg(feature = "llvm")]
use jaic::builtin_keys::{BitcodeOptimization, WorkspaceFlag};
use jaic::sema::Compiler;
#[cfg(feature = "llvm")]
use jaic::sema::Options;
#[cfg(feature = "llvm")]
use jaic::target::Target;
#[cfg(feature = "llvm")]
use jaic::target::{TargetCpu, TargetOs};
use jaic_cli_args::cli::{Cli, Flavor};

use super::parse::shown;
use super::timings;

#[cfg(all(
    feature = "lazy-llvm",
    any(feature = "dynamic-llvm", feature = "static-llvm")
))]
compile_error!(
    "`lazy-llvm` opens the backend as a library; build without `dynamic-llvm` and `static-llvm`"
);

/// Where code generation runs: in this executable (`dynamic-llvm`, `static-llvm`), or in the
/// library opened on the first build that writes native code (`lazy-llvm`); Cranelift's always
/// runs here (`-backend cranelift`). Linking stays here either way.
#[cfg(feature = "llvm")]
mod generate {
    use std::path::{Path, PathBuf};

    use jaic::ir::Program;
    use jaic_cli_args::cli::CodegenBackend;
    use jaic_native::{OptLevel, Options};

    /// Write `program` as `path` and, for LLVM, the objects of its other codegen units (`whole`:
    /// one object). Cranelift writes unoptimized builds unless `-backend llvm` was given; a
    /// build it cannot write goes to LLVM, and the `Backend` line says why. That line shows
    /// when `-backend` was given, and under `-verbose` otherwise.
    pub(super) fn with(
        backend: Option<CodegenBackend>,
        program: &Program,
        options: &Options,
        path: &Path,
        whole: bool,
    ) -> Result<Vec<PathBuf>, String> {
        let asked = backend.is_some();
        let chosen = backend.unwrap_or(if options.opt_level == OptLevel::O0 {
            CodegenBackend::Cranelift
        } else {
            CodegenBackend::Llvm
        });
        let reason = match chosen {
            CodegenBackend::Llvm => None,
            CodegenBackend::Cranelift => match cranelift(program, options, path)? {
                Ok(objects) => {
                    jaic::progress::tool(
                        "Backend",
                        &format!("cranelift {}", cranelift_version()),
                        asked,
                    );
                    return Ok(objects);
                }
                Err(reason) => Some(reason),
            },
        };
        let objects = if whole {
            object(program, options, path).map(|()| vec![path.into()])?
        } else {
            objects(program, options, path)?
        };
        let text = match reason {
            Some(reason) => format!("llvm {}, since {reason}", llvm_version()?),
            None => format!("llvm {}", llvm_version()?),
        };

        jaic::progress::tool("Backend", &text, asked);
        Ok(objects)
    }

    /// Cranelift's objects, or (inner `Err`) why it cannot write this build.
    fn cranelift(
        program: &Program,
        options: &Options,
        path: &Path,
    ) -> Result<Result<Vec<PathBuf>, String>, String> {
        match jaic_cranelift::emit_objects(program, options, path) {
            Ok(objects) => Ok(Ok(objects)),
            Err(
                e @ jaic_cranelift::Error::Unsupported {
                    ..
                },
            ) => Ok(Err(e.to_string())),
            Err(jaic_cranelift::Error::Failed(message)) => Err(message),
        }
    }

    fn cranelift_version() -> &'static str {
        jaic_cranelift::VERSION
    }

    #[cfg(not(feature = "lazy-llvm"))]
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the lazy library's version can fail to load"
    )]
    fn llvm_version() -> Result<&'static str, String> {
        Ok(jaic_llvm::VERSION)
    }

    #[cfg(feature = "lazy-llvm")]
    fn llvm_version() -> Result<&'static str, String> {
        Ok(backend()?.version())
    }

    /// Write `program` as the one object file `path`.
    #[cfg(not(feature = "lazy-llvm"))]
    fn object(program: &Program, options: &Options, path: &Path) -> Result<(), String> {
        jaic_llvm::emit_object(program, options, path)
    }

    /// Write `program` as `path` and the objects of its other codegen units.
    #[cfg(not(feature = "lazy-llvm"))]
    fn objects(program: &Program, options: &Options, path: &Path) -> Result<Vec<PathBuf>, String> {
        jaic_llvm::emit_objects(program, options, path)
    }

    /// Write `program` as the one object file `path`.
    #[cfg(feature = "lazy-llvm")]
    fn object(program: &Program, options: &Options, path: &Path) -> Result<(), String> {
        backend()?.emit_object(program, options, path)
    }

    /// Write `program` as `path` and the objects of its other codegen units.
    #[cfg(feature = "lazy-llvm")]
    fn objects(program: &Program, options: &Options, path: &Path) -> Result<Vec<PathBuf>, String> {
        backend()?.emit_objects(program, options, path)
    }

    /// The library, opened on first use; `-timings` shows the time as `load backend`.
    #[cfg(feature = "lazy-llvm")]
    fn backend() -> Result<&'static jaic_native::backend::Backend, String> {
        crate::timings::time("load backend", jaic_native::backend::load)
    }
}

/// Write the top-level program. `-exe`, `-output_path`, `-intermediate_path` and the
/// optimization options override what the metaprogram set.
pub(super) fn build(
    compiler: &mut Compiler,
    cli: &Cli,
    source: &Path,
    mut settings: BuildSettings,
) -> Result<(), String> {
    let name = cli.exe.clone().unwrap_or_else(|| {
        if settings.output_executable_name.is_empty() {
            source
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            settings.output_executable_name.clone()
        }
    });
    let dir = cli
        .output_path
        .clone()
        .unwrap_or_else(|| PathBuf::from(&settings.output_path));
    let output = dir.join(name);

    // `-exe` names a file: an extension written there is kept as it is (`-exe bin/app.out`).
    // A program name (the source's stem, `output_executable_name`) never carries one, so
    // `21.3_check` still gets the platform's.
    if cli
        .exe
        .as_deref()
        .is_some_and(|exe| Path::new(exe).extension().is_some())
    {
        settings.append_extension = false;
    }

    if let Some(intermediate) = &cli.intermediate_path {
        settings.intermediate_path = intermediate.to_string_lossy().into_owned();
    }

    if let Some(level) = cli.opt_level.or(cli.flavor.map(Flavor::level)) {
        // `-O` and the flavors stand for a whole build: the metaprogram's code generation
        // switches go too.
        settings.optimization = level;
        settings.machine_code_optimization = MachineCodeOptimization::Unset;
        settings.llvm_switches.clear();
        settings.frame_pointers = None;
    }

    if settings.use_custom_link_command {
        // Nothing waits for the top-level program's messages, so nothing could link it.
        return Err(
            "`use_custom_link_command` is set for the top-level program, which no \
             metaprogram links\nhelp: set it on a workspace the metaprogram creates and link \
             on READY_FOR_CUSTOM_LINK_COMMAND"
                .into(),
        );
    }

    timings::time("prepare output", || compiler.prepare_compiled_output())
        .map_err(|error| compiler.render(&error))?;
    native_backend(cli).write_output(&compiler.out.program, &settings, &output)?;

    if cli.verbose {
        eprintln!("jaic: wrote {}", shown(&output));
    }

    Ok(())
}

#[cfg(feature = "llvm")]
pub(super) fn native_backend(cli: &Cli) -> NativeBackend {
    NativeBackend {
        codegen: cli.backend,
        emit_ir: cli.emit_ir.clone(),
        debug_info: !cli.no_debug_info,
        target: cli.build_for,
        explicit_target: cli.shared.target.is_some()
            || cli.shared.os.is_some()
            || cli.shared.cpu.is_some(),
        link_args: cli.link_args.clone(),
        sanitize: cli
            .sanitize
            .iter()
            .map(String::as_str)
            .chain(cli.coverage.then_some("coverage"))
            .collect::<Vec<_>>()
            .join(","),
        no_inline: cli.no_inline,
        no_split: cli.no_split,
        switches: codegen_switches(&cli.tuning),
    }
}

/// Code generation switches that hold for every workspace a backend writes.
#[cfg(feature = "llvm")]
#[derive(Clone, Default)]
struct CodegenSwitches {
    units: Option<usize>,
    split_units: Option<usize>,
    verify_ir: bool,
    o0_passes: Option<String>,
}

#[cfg(feature = "llvm")]
impl CodegenSwitches {
    /// The `jaic_native::Codegen` fields these set; the rest is the default.
    fn codegen(&self) -> jaic_native::Codegen {
        jaic_native::Codegen {
            units: self.units,
            split_units: self.split_units,
            verify_ir: self.verify_ir.then_some(true),
            o0_passes: self.o0_passes.clone(),
            ..Default::default()
        }
    }
}

#[cfg(feature = "llvm")]
fn codegen_switches(tuning: &jaic_cli_args::tuning::Tuning) -> CodegenSwitches {
    CodegenSwitches {
        units: tuning.codegen_units,
        split_units: tuning.split_units,
        verify_ir: tuning.verify_ir,
        o0_passes: tuning.o0_passes.clone(),
    }
}

/// Without the `llvm` feature (an interpreter-only build, e.g. for a host without LLVM
/// libraries) a build reports that it cannot write native output.
#[cfg(not(feature = "llvm"))]
pub(super) fn native_backend(_cli: &Cli) -> NoBackend {
    NoBackend
}

#[cfg(not(feature = "llvm"))]
pub(super) struct NoBackend;

#[cfg(not(feature = "llvm"))]
impl OutputBackend for NoBackend {
    fn write_output(
        &mut self,
        _program: &jaic::ir::Program,
        _settings: &BuildSettings,
        _output: &Path,
    ) -> Result<(), String> {
        Err("this jaic was built without the `llvm` feature and cannot write native output".into())
    }
}

/// Native output through `jaic-llvm` (or `jaic-cranelift`) and the system linker.
#[cfg(feature = "llvm")]
pub(super) struct NativeBackend {
    /// `-backend`: which code generator writes the objects; `None` picks by optimization level.
    codegen: Option<jaic_cli_args::cli::CodegenBackend>,
    emit_ir: Option<PathBuf>,
    debug_info: bool,
    /// What to build for; `None` for the host.
    pub(super) target: Option<Target>,
    /// An explicit host OS/CPU still overrides workspace output settings.
    explicit_target: bool,
    /// `-link_arg`: linker arguments after the metaprogram's.
    link_args: Vec<OsString>,
    /// The `-sanitize` lists, comma-joined (empty: no sanitizers).
    sanitize: String,
    /// `-no_inline` and `-no_split`: they hold for every workspace this backend writes.
    no_inline: bool,
    no_split: bool,
    switches: CodegenSwitches,
}

/// What one write of a workspace's output needs, worked out from its settings.
#[cfg(feature = "llvm")]
struct Prepared {
    output: PathBuf,
    /// The first object file (`emit_objects` numbers the others after it).
    object: PathBuf,
    /// The objects stay after linking, for the debugger.
    keep_objects: bool,
    target: Option<Target>,
    options: jaic_native::Options,
    /// Linker arguments beyond the metaprogram's (`-mmacosx-version-min`).
    extra_link_args: Vec<OsString>,
}

#[cfg(feature = "llvm")]
impl NativeBackend {
    pub(super) fn workspace_target(
        &self,
        settings: &BuildSettings,
    ) -> Result<Option<Target>, String> {
        if self.explicit_target {
            return Ok(self.target);
        }

        if settings.llvm_target.is_some() {
            return Ok(settings.llvm_target);
        }

        let host = Options::host();
        let os = settings.os.unwrap_or(host.os);
        let cpu = settings.cpu.unwrap_or(host.cpu);

        if os == TargetOs::Wasm {
            return Ok(Some(Target::wasm_module()));
        }

        if os == TargetOs::None {
            if cpu != TargetCpu::Arm64 {
                return Err(
                    "a freestanding workspace (`os_target = .NONE`) supports only the ARM64 CPU"
                        .into(),
                );
            }

            return Ok(Some(Target::new(os, cpu)));
        }

        if cpu == TargetCpu::Wasm {
            return Err("a native workspace OS requires an X64 or ARM64 CPU".into());
        }

        if os == host.os && cpu == host.cpu {
            return Ok(None);
        }

        Ok(Some(match os {
            TargetOs::Windows => Target::windows(cpu, cfg!(target_os = "windows")),
            _ => Target::new(os, cpu),
        }))
    }

    fn prepare(&self, settings: &BuildSettings, output: &Path) -> Result<Prepared, String> {
        // Explicit CLI target wins; otherwise use the workspace's explicit LLVM
        // triple or its OS/CPU, including non-WASM child workspaces.
        let target = self.workspace_target(settings)?;
        let non_empty = |s: &String| (!s.is_empty()).then(|| s.clone());

        // Windows wants `.exe`/`.dll`/`.lib`; a name that does not end in it gets the platform's
        // (`21.3_check` becomes `21.3_check.exe`), unless `append_executable_filename_extension`
        // is off (by the metaprogram, or by an `-exe` path with its own extension).
        use jaic_native::OutputKind;
        let kind = match settings.output_type {
            OutputType::Executable => Some(OutputKind::Executable),
            OutputType::DynamicLibrary => Some(OutputKind::DynamicLibrary),
            OutputType::StaticLibrary => Some(OutputKind::StaticLibrary),
            OutputType::ObjectFile | OutputType::NoOutput => None,
        };
        let mut output = output.to_path_buf();

        if settings.append_extension
            && let Some(ext) = kind.and_then(|k| jaic_native::output_extension(target, k))
        {
            output = jaic_native::with_output_extension(&output, ext);
        }

        if output.is_dir() {
            let name = output.join("program");

            return Err(format!(
                "the output path `{}` is a directory\nhelp: name the file to write inside it, as in `-exe {}`",
                shown(&output),
                shown(&name)
            ));
        }

        let create_dir = |dir: &Path, what: &str| {
            std::fs::create_dir_all(dir).map_err(|e| {
                format!(
                    "could not create the {what} directory `{}`: {}\nhelp: choose another place with `-output_path`",
                    shown(dir),
                    jaic::io_reason(&e)
                )
            })
        };

        if let Some(dir) = output.parent().filter(|d| !d.as_os_str().is_empty()) {
            create_dir(dir, "output")?;
        }

        // Objects, IR and bitcode go to `intermediate_path` when it is set, else next to the
        // output.
        let file_name = output.file_name().unwrap_or_default().to_os_string();
        let intermediate = if settings.intermediate_path.is_empty() {
            output.parent().map(Path::to_path_buf).unwrap_or_default()
        } else {
            let dir = PathBuf::from(&settings.intermediate_path);

            create_dir(&dir, "intermediate")?;
            dir
        };
        let beside = |suffix: &str| {
            let mut name = file_name.clone();

            name.push(suffix);
            intermediate.join(name)
        };

        use jaic_native::OptLevel;
        let opt_level = match settings.optimization {
            BitcodeOptimization::O1 => OptLevel::O1,
            BitcodeOptimization::O2 => OptLevel::O2,
            BitcodeOptimization::Os => OptLevel::Os,
            BitcodeOptimization::Oz => OptLevel::Oz,
            BitcodeOptimization::O3 => OptLevel::O3,
            BitcodeOptimization::O0 | BitcodeOptimization::Unset => OptLevel::O0,
        };
        // `Build_Options.emit_debug_info = .NONE`, `llvm_options.preserve_debug_info = false`
        // (or `set_optimization(..., false)`) turn it off.
        let debug_info = self.debug_info
            && settings.emit_debug_info != Some(false)
            && settings.llvm_switch(WorkspaceFlag::LlvmPreserveDebugInfo) != Some(false);
        let sanitize = if self.sanitize.is_empty() {
            jaic_native::Sanitize::default()
        } else {
            jaic_native::Sanitize::parse(&self.sanitize)?
        };
        let macos = target.unwrap_or_else(Target::host).is_apple();
        let macos_version = (macos && !settings.minimum_os_version.is_empty())
            .then(|| settings.minimum_os_version.clone());
        let mut extra_link_args = Vec::new();

        if let Some(version) = &macos_version {
            extra_link_args.push(format!("-mmacosx-version-min={version}").into());
        }

        let switch = |flag: WorkspaceFlag| settings.llvm_switch(flag);
        let wanted = |on: bool, suffix: &str| on.then(|| beside(suffix));
        let codegen = jaic_native::Codegen {
            machine_level: match settings.machine_code_optimization {
                MachineCodeOptimization::None => Some(OptLevel::O0),
                MachineCodeOptimization::Less => Some(OptLevel::O1),
                MachineCodeOptimization::Default => Some(OptLevel::O2),
                MachineCodeOptimization::Aggressive => Some(OptLevel::O3),
                MachineCodeOptimization::Unset => None,
            },
            loop_unrolling: switch(WorkspaceFlag::LlvmEnableLoopUnrolling),
            loop_vectorization: switch(WorkspaceFlag::LlvmEnableLoopVectorization),
            slp_vectorization: switch(WorkspaceFlag::LlvmEnableSlpVectorization),
            merge_functions: switch(WorkspaceFlag::LlvmMergeFunctions),
            function_sections: switch(WorkspaceFlag::LlvmFunctionSections),
            disable_inlining: if self.no_inline {
                Some(true)
            } else {
                switch(WorkspaceFlag::LlvmDisableInlining)
            },
            tail_calls: switch(WorkspaceFlag::LlvmEnableTailCalls),
            split_modules: switch(WorkspaceFlag::LlvmEnableSplitModules),
            single_unit: self.no_split,
            frame_pointers: settings.frame_pointers,
            no_red_zone: settings.disable_redzone,
            ir_after: wanted(settings.output_llvm_ir, ".ll"),
            bitcode_after: wanted(settings.output_bitcode, ".bc"),
            bitcode_before: wanted(
                settings.output_bitcode_before_optimizations,
                ".unoptimized.bc",
            ),
            macos_version,
            ..self.switches.codegen()
        };
        // `-emit_ir` wins over `output_llvm_ir_before_optimizations`.
        let emit_ir = self.emit_ir.clone().or_else(|| {
            wanted(
                settings.output_llvm_ir_before_optimizations,
                ".unoptimized.ll",
            )
        });
        let options = jaic_native::Options {
            opt_level,
            target,
            emit_ir,
            debug_info,
            sanitize,
            cpu: non_empty(&settings.llvm_cpu),
            features: non_empty(&settings.llvm_features),
            codegen,
        };
        // An unoptimized macOS executable or library keeps its objects, in `.build/` beside the
        // output (or in the intermediate directory): the debugger reads the DWARF from them
        // (`docs/native/debug-info.md`). Every other build deletes its objects after linking. A
        // sanitized build still writes the dSYM: the sanitizer's symbolizer does not read the debug
        // map on every macOS, and its reports need file and line.
        let keep_objects = debug_info
            && macos
            && opt_level == OptLevel::O0
            && self.sanitize.is_empty()
            && matches!(
                settings.output_type,
                OutputType::Executable | OutputType::DynamicLibrary
            )
            && jacket_config::env::DSYM.os().is_none();

        // Every other macOS build with debug information collects a dSYM after linking: find out
        // now that `dsymutil` is there, not after the compile and link.
        if debug_info
            && macos
            && !keep_objects
            && matches!(
                settings.output_type,
                OutputType::Executable | OutputType::DynamicLibrary
            )
        {
            jaic_native::require_dsymutil()?;
        }

        let kept_dir = if settings.intermediate_path.is_empty() {
            intermediate.join(".build")
        } else {
            intermediate.clone()
        };

        if settings.output_type != OutputType::ObjectFile {
            remove_stale_objects(&kept_dir, &file_name);
        }

        let object = if settings.output_type == OutputType::ObjectFile {
            output.clone()
        } else if keep_objects {
            kept_dir.join(beside(".o").file_name().unwrap_or_default())
        } else {
            beside(".o")
        };

        // Creating the object file now finds out, with the system's reason, when that place
        // cannot be written, rather than from LLVM or the linker after code generation.
        if keep_objects {
            std::fs::create_dir_all(&kept_dir).map_err(|e| {
                format!(
                    "could not create the object directory `{}`: {}",
                    shown(&kept_dir),
                    jaic::io_reason(&e)
                )
            })?;
        }

        std::fs::File::create(&object).map_err(|e| {
            format!(
                "cannot write `{}`: {}\nhelp: choose a directory you can write to with `-output_path`",
                shown(&object),
                jaic::io_reason(&e)
            )
        })?;
        Ok(Prepared {
            output,
            object,
            keep_objects,
            target,
            options,
            extra_link_args,
        })
    }
}

/// Delete the objects an earlier build of `file_name` left in `dir` (`<name>.o`, `<name>.o.N.o`),
/// so a build with fewer codegen units leaves none behind. The directory itself stays: concurrent
/// builds into the same output directory share it, and removing it would race their writes.
#[cfg(feature = "llvm")]
fn remove_stale_objects(dir: &Path, file_name: &std::ffi::OsStr) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let prefix = file_name.to_string_lossy().into_owned();

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // `<name>.o`, then `<name>.o.N.o` for the other codegen units.
        let stale = name.strip_prefix(&prefix).is_some_and(|rest| {
            rest == ".o"
                || rest
                    .strip_prefix(".o.")
                    .and_then(|r| r.strip_suffix(".o"))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        });

        if stale {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The `#program_export` names that reach the linker as arguments rather than in the objects
/// (`Target::exports_through_linker`).
#[cfg(feature = "llvm")]
fn linker_exports(program: &jaic::ir::Program, target: Target) -> Vec<String> {
    program
        .funcs
        .iter()
        .flatten()
        .filter_map(|f| match &f.linkage {
            jaic::ir::Linkage::Export(name) if target.exports_through_linker(name) => {
                Some(name.clone())
            }
            _ => None,
        })
        .collect()
}

/// Where the libraries built for `target` are, when it is not the host.
#[cfg(feature = "llvm")]
fn cross_library_dirs(target: Option<Target>) -> Vec<PathBuf> {
    target
        .filter(|target| *target != Target::host())
        .map(|target| {
            jaic_toolchain::native_libs::cross_lib_dirs(
                &jaic_toolchain::System,
                &jaic::default_stdlib_dir(),
                target,
            )
        })
        .unwrap_or_default()
}

#[cfg(feature = "llvm")]
impl OutputBackend for NativeBackend {
    fn write_output(
        &mut self,
        program: &jaic::ir::Program,
        settings: &BuildSettings,
        output: &Path,
    ) -> Result<(), String> {
        let Prepared {
            output,
            object,
            keep_objects,
            target,
            options,
            extra_link_args,
        } = self.prepare(settings, output)?;
        let output = output.as_path();
        let whole = matches!(
            settings.output_type,
            OutputType::ObjectFile | OutputType::NoOutput
        );
        let exports = linker_exports(program, target.unwrap_or_else(Target::host));

        if let Some(name) = exports.first()
            && matches!(
                settings.output_type,
                OutputType::ObjectFile | OutputType::StaticLibrary
            )
        {
            return Err(format!(
                "`#program_export \"{name}\"` cannot be marked in an object for the Microsoft linkers, \
                 which read non-ASCII export names differently; build an executable or a DLL, or \
                 pass `/EXPORT:{name}` to the linker yourself"
            ));
        }

        let objects = timings::time("codegen", || {
            generate::with(self.codegen, program, &options, &object, whole)
        })?;

        if whole {
            return Ok(());
        }

        let debug_info = options.debug_info;
        let libraries = jaic_native::used_libraries(program);
        let wasm = target.is_some_and(jaic::target::Target::is_wasm);
        let freestanding = target.filter(|t| t.is_freestanding());
        // The metaprogram's linker arguments, then `-link_arg`.
        let metaprogram_args: Vec<OsString> = settings
            .additional_linker_arguments
            .iter()
            .map(OsString::from)
            .chain(self.link_args.iter().cloned())
            .collect();
        let mut link_args = metaprogram_args.clone();

        link_args.extend(extra_link_args);
        let cross_library_dirs = cross_library_dirs(target);
        let linked = timings::time("link", || match settings.output_type {
            OutputType::ObjectFile | OutputType::NoOutput => unreachable!(),
            OutputType::Executable | OutputType::DynamicLibrary if wasm => {
                let start = jaic::ir::Linkage::Export("_start".into());

                jaic_native::link_wasm(&jaic_native::WasmLink {
                    objects: &objects,
                    memory64: target.is_none_or(|t| !t.memory32),
                    libraries: &libraries,
                    output,
                    has_start: settings.output_type == OutputType::Executable
                        && program.funcs.iter().flatten().any(|f| f.linkage == start),
                    strip_debug: !debug_info,
                    extra_args: &metaprogram_args,
                })
            }
            OutputType::DynamicLibrary if freestanding.is_some() => Err(
                "a freestanding target has no dynamic linking, so it cannot build a shared library"
                    .into(),
            ),
            OutputType::Executable if let Some(target) = freestanding => {
                jaic_native::link_freestanding(&jaic_native::FreestandingLink {
                    objects: &objects,
                    libraries: &libraries,
                    output,
                    target,
                    strip_debug: !debug_info,
                    extra_args: &metaprogram_args,
                })
            }
            OutputType::Executable | OutputType::DynamicLibrary => {
                jaic_native::link(&jaic_native::LinkRequest {
                    objects: &objects,
                    libraries: &libraries,
                    output,
                    dynamic_library: settings.output_type == OutputType::DynamicLibrary,
                    extra_args: &link_args,
                    target,
                    sanitize: options.sanitize,
                    debug_info,
                    cross_library_dirs: &cross_library_dirs,
                    exports: &exports,
                })
            }
            OutputType::StaticLibrary => jaic_native::archive(&objects, output, target),
        });
        let linked = linked.and_then(|()| jaic::build::report_executable(settings, output));
        // macOS linkers leave DWARF in the objects and record where they are. An unoptimized
        // build keeps its objects for the debugger to read (the `dsymutil` pass would be a
        // tenth of the build); any other collects the DWARF into `output.dSYM` first.
        let macho = debug_info
            && linked.is_ok()
            && target.unwrap_or_else(Target::host).is_apple()
            && settings.output_type != OutputType::StaticLibrary;

        if macho
            && !keep_objects
            && let Err(message) = timings::time("debug info", || jaic_native::write_dsym(output))
        {
            eprintln!("warning: {message}");
        }

        if !(keep_objects && linked.is_ok()) {
            for object in &objects {
                let _ = std::fs::remove_file(object);
            }
        }

        linked
    }

    fn write_objects(
        &mut self,
        program: &jaic::ir::Program,
        settings: &BuildSettings,
        output: &Path,
    ) -> Result<jaic::build::LinkObjects, String> {
        let prepared = self.prepare(settings, output)?;
        let objects = timings::time("codegen", || {
            generate::with(
                self.codegen,
                program,
                &prepared.options,
                &prepared.object,
                false,
            )
        })?;
        let libraries = jaic_native::used_libraries(program);
        let inputs = jaic_native::link_inputs(
            &libraries,
            prepared.target,
            &cross_library_dirs(prepared.target),
        )?;

        jaic::build::report_executable(settings, &prepared.output)?;
        Ok(jaic::build::LinkObjects {
            objects: objects.iter().map(|o| o.display().to_string()).collect(),
            system_libraries: inputs.system_libraries,
            user_libraries: inputs.user_libraries,
        })
    }
}
