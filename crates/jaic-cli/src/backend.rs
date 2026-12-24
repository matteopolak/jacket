//! Building workspaces and the native output backend (LLVM, or Cranelift with `-backend`).
use std::path::Path;

use jaic::build::{BuildSettings, OutputBackend};
use jaic::builtin_keys::MachineCodeOptimization;
use jaic::sema::Compiler;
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

/// Without the `llvm` feature (an interpreter-only build, e.g. for a host without LLVM
/// libraries) a build reports that it cannot write native output.
#[cfg(not(feature = "llvm"))]
mod native {
    use std::path::Path;

    use jaic::build::{BuildSettings, OutputBackend};
    use jaic_cli_args::cli::Cli;

    /// This build cannot write native output.
    pub(crate) const HAS_NATIVE_BACKEND: bool = false;

    pub(crate) fn native_backend(
        _cli: &Cli,
        _cache: Option<std::sync::Arc<jaic::sema::unit_cache::UnitCache>>,
    ) -> NoBackend {
        NoBackend
    }

    pub(crate) struct NoBackend;

    impl OutputBackend for NoBackend {
        fn write_output(
            &mut self,
            _program: &mut jaic::ir::Program,
            _settings: &BuildSettings,
            _output: &Path,
        ) -> Result<(), String> {
            Err(super::NO_NATIVE_BACKEND.into())
        }
    }
}

#[cfg(feature = "llvm")]
mod native;

pub(crate) use native::native_backend;

/// What stops a build.
pub(crate) enum BuildFailure {
    /// This jaic was built without the `llvm` feature, so it cannot write native output. It
    /// exits with `NO_NATIVE_BACKEND_STATUS`, which tools read instead of the message.
    NoNativeBackend,
    /// Any other failure, as the message to print.
    Message(String),
}

impl From<&str> for BuildFailure {
    fn from(message: &str) -> Self {
        BuildFailure::Message(message.into())
    }
}

impl From<String> for BuildFailure {
    fn from(message: String) -> Self {
        BuildFailure::Message(message)
    }
}

/// What `NO_NATIVE_BACKEND_STATUS` means, as printed.
pub(crate) const NO_NATIVE_BACKEND: &str =
    "this jaic was built without the `llvm` feature and cannot write native output";

/// The code generator of an unoptimized build that neither `-backend` nor `-unoptimized_backend`
/// names, for every target but wasm, where it is `direct` (`backend/native.rs`).
#[cfg(feature = "llvm")]
pub(crate) const UNOPTIMIZED_DEFAULT: jaic_cli_args::cli::CodegenBackend =
    jaic_cli_args::cli::CodegenBackend::Cranelift;

/// What the backend that writes a build lowers itself: `-backend`'s, or without it Cranelift for
/// an unoptimized build and LLVM otherwise. A build Cranelift cannot write goes to LLVM, which
/// lowers every construct, so what Cranelift lacks is prepared for it and costs nothing there.
pub(crate) fn capabilities(
    backend: Option<jaic_cli_args::cli::CodegenBackend>,
    unoptimized: bool,
) -> jaic::ir::Capabilities {
    use jaic_cli_args::cli::CodegenBackend;

    match backend {
        Some(CodegenBackend::Direct) => jaic_direct::CAPABILITIES,
        #[cfg(feature = "llvm")]
        Some(CodegenBackend::Cranelift) => jaic_cranelift::CAPABILITIES,
        #[cfg(feature = "llvm")]
        None if unoptimized => capabilities(Some(UNOPTIMIZED_DEFAULT), true),
        // LLVM, which also has `<N x T>` for every element-wise vector operation.
        _ => jaic::ir::Capabilities {
            vectors: jaic::ir::VectorOps::All,
            ..jaic::ir::Capabilities::ALL
        },
    }
}

/// Write the top-level program. `-exe`, `-output_path`, `-intermediate_path` and the
/// optimization options override what the metaprogram set.
pub(super) fn build(
    compiler: &mut Compiler,
    cli: &Cli,
    source: &Path,
    mut settings: BuildSettings,
) -> Result<(), BuildFailure> {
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
        .unwrap_or_else(|| settings.output_dir());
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

    let mut backend = native_backend(cli, compiler.options.unit_cache.clone());

    for path in [
        Some(backend.output_file(&settings, &output)?),
        cli.emit_ir.clone(),
    ]
    .iter()
    .flatten()
    {
        jaic::build::check_not_a_source(compiler, path)?;
    }

    let caps = backend.capabilities(&settings);

    timings::time("prepare output", || {
        compiler.prepare_compiled_output_for(&caps)
    })
    .map_err(|error| compiler.render(&error))?;
    timings::codegen_input(&compiler.out.program);

    if !native::HAS_NATIVE_BACKEND {
        return Err(BuildFailure::NoNativeBackend);
    }

    backend.write_output(&mut compiler.out.program, &settings, &output)?;
    jaic::progress::output_written(settings.is_optimized());

    if cli.verbose {
        eprintln!("jaic: wrote {}", shown(&output));
    }

    Ok(())
}
