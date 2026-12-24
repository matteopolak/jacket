//! Native output through `jaic-llvm` (or `jaic-cranelift`) and the system linker.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use jaic::build::{BuildSettings, OutputBackend, OutputType};
use jaic::builtin_keys::{BitcodeOptimization, MachineCodeOptimization, WorkspaceFlag};
use jaic::sema::Options;
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_cli_args::cli::Cli;

use crate::parse::shown;
use crate::timings;

mod scratch;
use scratch::Scratch;
mod staged;
use staged::Staged;

/// Where code generation runs: in this executable (`dynamic-llvm`, `static-llvm`), or in the
/// library opened on the first build that writes native code (`lazy-llvm`); Cranelift's always
/// runs here (`-backend cranelift`). Linking stays here either way.
mod generate {
    use std::path::{Path, PathBuf};

    use jaic::ir::Program;
    use jaic_cli_args::cli::CodegenBackend;
    use jaic_native::{OptLevel, Options};

    /// Write `program` as `path` and, for LLVM, the objects of its other codegen units (`whole`:
    /// one object). [`crate::backend::UNOPTIMIZED_DEFAULT`] writes unoptimized builds unless a flag names
    /// another. `named`: `backend` came from `-backend` (or a profile), not from a default.
    /// A build Cranelift cannot write goes to LLVM, and so does one `direct` cannot write when
    /// it is only the default; the `Backend` line marks it `(fallback: ...)`. `-backend direct`
    /// fails instead. The line shows with the other status lines, and under
    /// `-verbose` everywhere.
    pub(super) fn with(
        backend: Option<CodegenBackend>,
        named: bool,
        program: &mut Program,
        options: &Options,
        path: &Path,
        whole: bool,
    ) -> Result<Vec<PathBuf>, String> {
        let chosen = backend.unwrap_or(if options.opt_level == OptLevel::O0 {
            crate::backend::UNOPTIMIZED_DEFAULT
        } else {
            CodegenBackend::Llvm
        });
        let written = match chosen {
            CodegenBackend::Llvm => Ok(None),
            CodegenBackend::Direct => direct(program, options, path, named)?.map(Some),
            CodegenBackend::Cranelift => cranelift(program, options, path)?.map(|objects| {
                let version = format!("cranelift {}", cranelift_version());

                jaic::progress::tool("Backend", &version, true);
                Some(objects)
            }),
        };
        let reason = match written {
            Ok(Some(objects)) => return Ok(objects),
            Ok(None) => None,
            Err(reason) => Some(reason),
        };
        let objects = if whole {
            object(program, options, path).map(|()| vec![path.into()])?
        } else {
            objects(program, options, path)?
        };
        let text = match reason {
            Some(reason) => format!("llvm {} (fallback: {reason})", llvm_version()?),
            None => format!("llvm {}", llvm_version()?),
        };

        jaic::progress::tool("Backend", &text, true);
        Ok(objects)
    }

    /// The objects this build's LLVM code generator keeps under `root`. They are its own: it is
    /// named by the contents of the file it is in.
    #[cfg_attr(not(feature = "lazy-llvm"), expect(clippy::unnecessary_wraps))]
    pub(super) fn object_cache(root: PathBuf) -> Result<jaic_native::ObjectCache, String> {
        use jaic::sema::unit_cache::disk;

        let folder = jacket_config::jaic_cache_dir().ok();
        let build = disk::build_stamp(folder.as_deref());
        #[cfg(feature = "lazy-llvm")]
        let build = {
            let library = backend()?.path();
            let stamp = disk::remembered_stamp(folder.as_deref().unwrap_or(&root), library)
                .ok_or_else(|| format!("could not read `{}`", library.display()))?;

            build.rotate_left(32) ^ stamp
        };

        Ok(jaic_native::ObjectCache::new(root, build))
    }

    /// Cranelift's objects, or (inner `Err`) why it cannot write this build.
    fn cranelift(
        program: &mut Program,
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

    /// The `direct` backend's objects compiled from jaic IR, or (inner `Err`) why it cannot
    /// write this build and LLVM should: the program is then whole. With `named` there is no
    /// such answer, and the build fails naming the first instruction it refuses.
    ///
    /// `direct` has no assembler for text, so the program's module assembly (`@Module_Asm`) goes
    /// to LLVM's, the one `-backend llvm` parses it with, as an object of its own.
    fn direct(
        program: &mut Program,
        options: &Options,
        path: &Path,
        named: bool,
    ) -> Result<Result<Vec<PathBuf>, String>, String> {
        let module_asm = std::mem::take(&mut program.module_asm);
        // Only the check can leave the build to LLVM: what fails once code is being made stops it.
        let checked = match jaic_direct::check_build(program, options) {
            Ok(checked) => checked,
            Err(
                e @ jaic_direct::Error::Unsupported {
                    ..
                },
            ) if !named => {
                program.module_asm = module_asm;
                return Ok(Err(e.to_string()));
            }
            Err(e) => return Err(e.to_string()),
        };

        // Said rather than ignored: the count would hold had LLVM written this build.
        if options.codegen.units.is_some() {
            return Err(
                "`-codegen_units` does not apply to `direct`, which writes unoptimized builds\n\
                 help: build with `-O2`, or name `-backend llvm`"
                    .into(),
            );
        }

        let mut objects = jaic_direct::emit_checked(program, &checked, options, path)
            .map_err(|e| e.to_string())?;

        if !module_asm.is_empty() {
            let mut assembly = Program {
                module_asm,
                ..Program::default()
            };
            let asm_path = path.with_extension("module-asm.o");

            object(&mut assembly, options, &asm_path)?;
            objects.push(asm_path);
        }

        jaic::progress::tool("Backend", "direct", true);
        Ok(Ok(objects))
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
    fn object(program: &mut Program, options: &Options, path: &Path) -> Result<(), String> {
        jaic_llvm::emit_object(program, options, path)
    }

    /// Write `program` as `path` and the objects of its other codegen units.
    #[cfg(not(feature = "lazy-llvm"))]
    fn objects(
        program: &mut Program,
        options: &Options,
        path: &Path,
    ) -> Result<Vec<PathBuf>, String> {
        jaic_llvm::emit_objects(program, options, path)
    }

    /// Write `program` as the one object file `path`.
    #[cfg(feature = "lazy-llvm")]
    fn object(program: &mut Program, options: &Options, path: &Path) -> Result<(), String> {
        backend()?.emit_object(program, options, path)
    }

    /// Write `program` as `path` and the objects of its other codegen units.
    #[cfg(feature = "lazy-llvm")]
    fn objects(
        program: &mut Program,
        options: &Options,
        path: &Path,
    ) -> Result<Vec<PathBuf>, String> {
        backend()?.emit_objects(program, options, path)
    }

    /// The library, opened on first use; `-timings_raw` shows the time as `load backend`.
    #[cfg(feature = "lazy-llvm")]
    fn backend() -> Result<&'static jaic_native::backend::Backend, String> {
        crate::timings::time("load backend", jaic_native::backend::load)
    }
}

/// This build can write native output.
pub(crate) const HAS_NATIVE_BACKEND: bool = true;

pub(crate) fn native_backend(
    cli: &Cli,
    cache: Option<std::sync::Arc<jaic::sema::unit_cache::UnitCache>>,
) -> NativeBackend {
    NativeBackend {
        code_store: cache.map(jaic_native::CodeStore::new),
        objects: cli.tuning.cache.clone().filter(|_| cli.tuning.module_units),
        codegen: cli.backend,
        unoptimized_codegen: cli.unoptimized_backend,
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
#[derive(Clone, Default)]
struct CodegenSwitches {
    units: Option<usize>,
    module_units: bool,
    split_units: Option<usize>,
    verify_ir: bool,
    o0_passes: Option<String>,
}

impl CodegenSwitches {
    /// The `jaic_native::Codegen` fields these set; the rest is the default.
    fn codegen(&self) -> jaic_native::Codegen {
        jaic_native::Codegen {
            units: self.units,
            module_units: self.module_units,
            split_units: self.split_units,
            verify_ir: self.verify_ir.then_some(true),
            o0_passes: self.o0_passes.clone(),
            ..Default::default()
        }
    }
}

fn codegen_switches(tuning: &jaic_cli_args::tuning::Tuning) -> CodegenSwitches {
    CodegenSwitches {
        units: tuning.codegen_units,
        module_units: tuning.module_units,
        split_units: tuning.split_units,
        verify_ir: tuning.verify_ir,
        o0_passes: tuning.o0_passes.clone(),
    }
}

/// Native output through `jaic-llvm` (or `jaic-cranelift`) and the system linker.
pub(crate) struct NativeBackend {
    /// Where compiled functions are kept between builds, when the build has a cache folder.
    code_store: Option<jaic_native::CodeStore>,
    /// The cache folder, where the objects of a `-module_units` build are kept as well.
    objects: Option<PathBuf>,
    /// `-backend`: which code generator writes the objects; `None` picks by optimization level.
    codegen: Option<jaic_cli_args::cli::CodegenBackend>,
    /// `-unoptimized_backend`: the code generator of an unoptimized build `-backend` leaves open.
    unoptimized_codegen: Option<jaic_cli_args::cli::CodegenBackend>,
    emit_ir: Option<PathBuf>,
    debug_info: bool,
    /// What to build for; `None` for the host.
    pub(crate) target: Option<Target>,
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
struct Prepared {
    output: PathBuf,
    /// The first object file (`emit_objects` numbers the others after it).
    object: PathBuf,
    /// The objects stay after linking, for the debugger.
    keep_objects: bool,
    /// Where the objects of a build that links go (`None`: they are the output, or stay).
    scratch: Option<Scratch>,
    target: Option<Target>,
    options: jaic_native::Options,
    /// Linker arguments beyond the metaprogram's (`-mmacosx-version-min`).
    extra_link_args: Vec<OsString>,
}

impl NativeBackend {
    pub(crate) fn workspace_target(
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

    /// `links`: this call links the objects and drops them, rather than handing them out.
    fn prepare(
        &self,
        settings: &BuildSettings,
        output: &Path,
        links: bool,
    ) -> Result<Prepared, String> {
        // Explicit CLI target wins; otherwise use the workspace's explicit LLVM
        // triple or its OS/CPU, including non-WASM child workspaces.
        let target = self.workspace_target(settings)?;
        let non_empty = |s: &String| (!s.is_empty()).then(|| s.clone());

        let output = self.output_file(settings, output)?;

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
        let intermediate = if let Some(dir) = settings.intermediate_dir() {
            create_dir(&dir, "intermediate")?;
            dir
        } else {
            output.parent().map_or_default(Path::to_path_buf)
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
        let macos_version = (target.unwrap_or_else(Target::host).is_macos()
            && !settings.minimum_os_version.is_empty())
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
            code_store: self.code_store.clone(),
            object_cache: self
                .objects
                .clone()
                .filter(|_| opt_level != OptLevel::O0)
                .map(generate::object_cache)
                .transpose()?,
        };
        // An unoptimized macOS executable or library keeps its objects, in `.build/` beside the
        // output (or in the intermediate directory): the debugger reads the DWARF from them
        // (`docs/targets/debug-info.md`). Every other build deletes its objects after linking. A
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

        let ours = keep_objects || settings.intermediate_path.is_empty();

        if settings.output_type != OutputType::ObjectFile && ours {
            remove_stale_objects(&kept_dir, &file_name);
        }

        let object = if settings.output_type == OutputType::ObjectFile {
            output.clone()
        } else if keep_objects {
            kept_dir.join(beside(".o").file_name().unwrap_or_default())
        } else {
            beside(".o")
        };
        let cannot_write = |path: &Path, e: &std::io::Error| {
            format!(
                "cannot write `{}`: {}\nhelp: choose a directory you can write to with `-output_path`",
                shown(path),
                jaic::io_reason(e)
            )
        };
        // The objects of a link are private to this process. They keep a stable path where the
        // output records it: a PDB names its objects.
        let windows_pdb = debug_info && target.unwrap_or_else(Target::host).os == TargetOs::Windows;
        let private = links
            && !keep_objects
            && !windows_pdb
            && !matches!(
                settings.output_type,
                OutputType::ObjectFile | OutputType::NoOutput
            );
        let scratch = private
            .then(|| Scratch::new(&intermediate, &file_name).map_err(|e| cannot_write(&object, &e)))
            .transpose()?;
        let object = match &scratch {
            Some(scratch) => scratch.path(object.file_name().unwrap_or_default()),
            None => object,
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

        std::fs::File::create(&object).map_err(|e| cannot_write(&object, &e))?;
        Ok(Prepared {
            output,
            object,
            keep_objects,
            scratch,
            target,
            options,
            extra_link_args,
        })
    }
}

/// Delete the objects an earlier build of `file_name` left in `dir` (`<name>.o`, `<name>.o.N.o`),
/// so a build with fewer codegen units leaves none behind. The directory itself stays: concurrent
/// builds into the same output directory share it, and removing it would race their writes.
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

/// Delete what a failed code generation wrote for `output`: the first object, which [`prepare`]
/// created empty (the output itself for an object file), and any other unit's.
///
/// [`prepare`]: NativeBackend::prepare
fn discard_objects(object: &Path, output: &Path) {
    let _ = std::fs::remove_file(object);

    if object != output
        && let (Some(dir), Some(name)) = (object.parent(), output.file_name())
    {
        remove_stale_objects(dir, name);
    }
}

/// The `#program_export` names that reach the linker as arguments rather than in the objects
/// (`Target::exports_through_linker`).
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
fn cross_library_dirs(target: Option<Target>) -> Vec<PathBuf> {
    target
        .filter(|target| *target != Target::host())
        .map_or_default(|target| {
            jaic_toolchain::native_libs::cross_lib_dirs(
                &jaic_toolchain::System,
                &jaic::default_stdlib_dir(),
                target,
            )
        })
}

impl NativeBackend {
    /// The code generator `-backend` names, else for an unoptimized build the one
    /// `-unoptimized_backend` names; `None` leaves the choice to `generate::with`.
    fn codegen_for(&self, unoptimized: bool) -> Option<jaic_cli_args::cli::CodegenBackend> {
        self.codegen
            .or_else(|| unoptimized.then_some(self.unoptimized_codegen).flatten())
    }
}

impl OutputBackend for NativeBackend {
    fn capabilities(&self, settings: &BuildSettings) -> jaic::ir::Capabilities {
        let unoptimized = matches!(
            settings.optimization,
            BitcodeOptimization::O0 | BitcodeOptimization::Unset
        );

        let codegen = self.codegen_for(unoptimized);
        let mut caps = super::capabilities(codegen, unoptimized);

        if codegen.or(unoptimized.then_some(crate::backend::UNOPTIMIZED_DEFAULT))
            == Some(jaic_cli_args::cli::CodegenBackend::Direct)
        {
            caps.vectors = jaic::ir::VectorOps::Pieces;
        }

        caps
    }

    // Windows wants `.exe`/`.dll`/`.lib`, the others `.so`, `.dylib` or `.a`; a name that does not
    // end in it gets the platform's (`21.3_check` becomes `21.3_check.exe`), unless
    // `append_executable_filename_extension` is off (by the metaprogram, or by an `-exe` path
    // with its own extension).
    fn output_file(&self, settings: &BuildSettings, output: &Path) -> Result<PathBuf, String> {
        use jaic::target::OutputKind;

        let kind = match settings.output_type {
            OutputType::Executable => OutputKind::Executable,
            OutputType::DynamicLibrary => OutputKind::DynamicLibrary,
            OutputType::StaticLibrary => OutputKind::StaticLibrary,
            OutputType::ObjectFile | OutputType::NoOutput => return Ok(output.to_path_buf()),
        };
        let target = self
            .workspace_target(settings)?
            .unwrap_or_else(Target::host);

        Ok(match target.output_extension(kind) {
            Some(extension) if settings.append_extension => {
                jaic::target::with_output_extension(output, extension)
            }
            _ => output.to_path_buf(),
        })
    }

    fn write_output(
        &mut self,
        program: &mut jaic::ir::Program,
        settings: &BuildSettings,
        output: &Path,
    ) -> Result<(), String> {
        let Prepared {
            output,
            object,
            keep_objects,
            scratch: _scratch,
            target,
            options,
            extra_link_args,
        } = self.prepare(settings, output, true)?;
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
            generate::with(
                self.codegen_for(options.opt_level == jaic_native::OptLevel::O0),
                self.codegen.is_some(),
                program,
                &options,
                &object,
                whole,
            )
        });

        timings::codegen_stages();
        let objects = objects.inspect_err(|_| discard_objects(&object, output))?;

        if let Some(store) = &options.code_store {
            store.flush();
        }

        if let Some(cache) = &options.object_cache {
            let (kept, made) = cache.counts();

            jaic::progress::tool("Objects", &format!("{kept} kept, {made} made"), true);
        }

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
        let staged = Staged::new(output).inspect_err(|_| discard_objects(&object, output))?;
        let final_output = output;
        let output = staged.output();
        let linked = timings::time("link", || match settings.output_type {
            OutputType::ObjectFile | OutputType::NoOutput => unreachable!(),
            OutputType::Executable | OutputType::DynamicLibrary if wasm => {
                let start = jaic::ir::Linkage::Export("_start".into());

                jaic_native::link_wasm(&jaic_native::WasmLink {
                    objects: &objects,
                    memory64: target.is_none_or(|t| !t.memory32),
                    libraries: &libraries,
                    library_dirs: &cross_library_dirs,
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
                    exports_procedures: program
                        .funcs
                        .iter()
                        .flatten()
                        .any(|f| matches!(f.linkage, jaic::ir::Linkage::Export(_))),
                    unoptimized: options.opt_level == jaic_native::OptLevel::O0,
                })
            }
            OutputType::StaticLibrary => jaic_native::archive(&objects, output, target),
        });
        let linked = linked.and_then(|()| staged.publish());
        let output = final_output;
        let linked = linked.and_then(|()| jaic::build::report_executable(settings, output));
        let linked = linked.and_then(|()| match jacket_config::env::DEBUG_TYPES.non_empty() {
            Some(folder) if settings.output_type == OutputType::Executable => {
                jaic::debug_table::Table::write(program, output, Path::new(&folder))
            }
            _ => Ok(()),
        });

        if linked.is_ok() {
            jaic::progress::note("output", &crate::parse::shown(output));
        }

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
        program: &mut jaic::ir::Program,
        settings: &BuildSettings,
        output: &Path,
    ) -> Result<jaic::build::LinkObjects, String> {
        let prepared = self.prepare(settings, output, false)?;
        let objects = timings::time("codegen", || {
            generate::with(
                self.codegen_for(prepared.options.opt_level == jaic_native::OptLevel::O0),
                self.codegen.is_some(),
                program,
                &prepared.options,
                &prepared.object,
                false,
            )
        });

        timings::codegen_stages();
        let objects =
            objects.inspect_err(|_| discard_objects(&prepared.object, &prepared.output))?;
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
