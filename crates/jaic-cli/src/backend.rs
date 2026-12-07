//! Building workspaces and the native output backend (LLVM, or Cranelift with `-backend`).
use std::path::{Path, PathBuf};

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

    pub(crate) fn native_backend(_cli: &Cli) -> NoBackend {
        NoBackend
    }

    pub(crate) struct NoBackend;

    impl OutputBackend for NoBackend {
        fn write_output(
            &mut self,
            _program: &jaic::ir::Program,
            _settings: &BuildSettings,
            _output: &Path,
        ) -> Result<(), String> {
            Err(
                "this jaic was built without the `llvm` feature and cannot write native output"
                    .into(),
            )
        }
    }
}

#[cfg(feature = "llvm")]
mod native;

pub(crate) use native::native_backend;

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
    timings::codegen_input(&compiler.out.program);
    native_backend(cli).write_output(&compiler.out.program, &settings, &output)?;

    if cli.verbose {
        eprintln!("jaic: wrote {}", shown(&output));
    }

    Ok(())
}
