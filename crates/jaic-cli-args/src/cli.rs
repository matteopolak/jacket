//! Parsed compiler settings, with no execution or backend initialization.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use argdef::{Args, Shell};
use jacket_config::driver::Driver;
use jaic::builtin_keys::BitcodeOptimization;
use jaic::sema::Options;
use jaic::target::{Target, TargetCpu, TargetOs};

use crate::options::{CliError, FLAVOR_CONFLICT, add_sanitizer, read_backend, store_level};
use crate::shared::SharedFlags;
use crate::tuning;

/// What jaic does with the program: build it (the default), only compile it, or interpret it.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    Check,
    Interp,
    #[default]
    Build,
}

impl Mode {
    /// Resolve mode switches with the same conflicts for the compiler and its consumers.
    pub fn from_flags(check: bool, interp: bool, deps: bool) -> Result<Self, CliError> {
        if check && interp {
            return Err(CliError::new("`-check` and `-interp` cannot be combined")
                .help("`-check` only compiles the program; `-interp` runs it in the interpreter"));
        }

        if deps && interp {
            return Err(CliError::new("`-deps` and `-interp` cannot be combined")
                .help("`-deps` only compiles the program and lists the files it read"));
        }

        Ok(match (check || deps, interp) {
            (true, _) => Self::Check,
            (_, true) => Self::Interp,
            _ => Self::Build,
        })
    }
}

/// The optimization flavor `-o`, `-od` and `-very_debug` stand for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    Optimized,
    OptimizedDebug,
    VeryDebug,
}

impl Flavor {
    /// The `llvm_options.bitcode_optimization_setting` this flavor builds with.
    pub fn level(self) -> BitcodeOptimization {
        match self {
            Flavor::Optimized => BitcodeOptimization::O2,
            Flavor::OptimizedDebug => BitcodeOptimization::O1,
            Flavor::VeryDebug => BitcodeOptimization::O0,
        }
    }
}

/// The code generator `-backend` picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodegenBackend {
    /// LLVM: every build; the default for optimized ones.
    Llvm,
    /// Cranelift: unoptimized native builds only (`crates/jaic-cranelift/src/lib.rs`).
    Cranelift,
    /// jaic IR compiled by the `direct` backend, written here (`crates/jaic-direct/src/lib.rs`):
    /// the default for unoptimized builds. Named with `-backend`, a build it cannot write fails.
    Direct,
}

/// The source text `-run "code"` adds to the program: the code in a `#run` block.
pub fn run_source(code: &str) -> String {
    format!("#run {{\n{}\n}};\n", ended(code))
}

/// `code` given on the command line, with the `;` it may leave out: on a line of its own, so that
/// a comment ending `code` does not take it.
fn ended(code: &str) -> String {
    if code.trim_end().ends_with([';', '}']) {
        code.to_string()
    } else {
        format!("{code}\n;")
    }
}

/// One `+Name` plugin with the arguments that follow it.
pub struct Plugin {
    /// The module name, without its module parameters.
    pub module: String,
    /// The text inside `Name(...)`: module parameters, `A=1,B=2`.
    parameters: Option<String>,
    /// The arguments after the plugin's name, up to the next `+Plugin` or boundary, as written.
    pub options: Vec<String>,
}

impl argdef::Group for Plugin {
    fn start(name: &str) -> Self {
        Plugin::parse(name)
    }

    fn push(&mut self, arg: &str) {
        self.options.push(arg.to_string());
    }
}

impl Plugin {
    /// Split a `Name` or `Name(A=1,B=2)` plugin argument.
    pub fn parse(spec: &str) -> Self {
        let (module, parameters) = match spec.split_once('(') {
            Some((module, rest)) => (module, Some(rest.strip_suffix(')').unwrap_or(rest))),
            None => (spec, None),
        };

        Plugin {
            module: module.to_string(),
            parameters: parameters.map(str::to_string),
            options: Vec::new(),
        }
    }

    /// Give module parameter `name` the value `value` unless the plugin already sets it.
    pub fn default_parameter(&mut self, name: &str, value: &str) {
        let set = self.parameters.as_deref().is_some_and(|parameters| {
            parameters.split(',').any(|assignment| {
                assignment
                    .split('=')
                    .next()
                    .is_some_and(|k| k.trim() == name)
            })
        });

        if !set {
            let assignment = format!("{name}={value}");

            match &mut self.parameters {
                Some(parameters) if !parameters.is_empty() => {
                    parameters.push(',');
                    parameters.push_str(&assignment);
                }
                parameters => *parameters = Some(assignment),
            }
        }
    }

    /// The module parameter list as it follows `#import "Name"`.
    pub fn import_parameters(&self) -> String {
        self.parameters
            .as_ref()
            .map_or_default(|parameters| format!("({parameters})"))
    }
}

impl Cli {
    /// The source `-add` and `-run` add to the program: every `-add` string, then every `-run`
    /// as a `#run` block, each in command-line order.
    pub fn added_sources(&self) -> Vec<String> {
        let code = self.shared.add.iter().map(|code| ended(code));

        code.chain(self.run.iter().map(|code| run_source(code)))
            .collect()
    }

    /// Whether diagnostics are printed without colour: `-no_color` or `--color never`.
    pub fn colorless(&self) -> bool {
        self.no_color || self.shared.color == Some(jaic::render::ColorChoice::Never)
    }

    /// The metaprogram `+Plugin` stands for, compiling `path`.
    pub fn plugin_metaprogram(&self, path: &Path, wasi: bool) -> String {
        let plugins: Vec<jaic::build::PluginImport> = self
            .plugins
            .iter()
            .map(|p| jaic::build::PluginImport {
                module: p.module.clone(),
                import_parameters: p.import_parameters(),
                options: p.options.clone(),
            })
            .collect();
        let added = self.added_sources();
        let triple = wasi
            .then(|| self.build_target().ok().flatten().map(|t| t.to_string()))
            .flatten();

        jaic::build::plugin_metaprogram(&jaic::build::PluginProgram {
            plugins: &plugins,
            main_file: path,
            exe: self.exe.as_deref(),
            output_path: self.output_path.as_deref(),
            added_sources: &added,
            wasi_triple: triple.as_deref(),
        })
    }
}

/// compile, check and run Jai programs
///
/// By default jaic builds a native executable. Options may come before or after the file.
// The doc comments are `-help` text: names and variables stay unquoted.
#[allow(clippy::doc_markdown, clippy::duplicated_attributes)]
#[derive(Default, Args)]
#[args(
    name = "jaic",
    version = env!("CARGO_PKG_VERSION"),
    usage = "jaic [options] file.jai [options] [+Plugin [plugin options...]]... [- metaprogram args...] [-- program args...]",
    sections = ["Modes", "Program", "Output (building only)", "Plugins", "Diagnostics and output"],
)]
pub struct Cli {
    // `-check`, `-interp` and `-deps` are read into `mode` by `Mode::from_flags`.
    /// compile the program without running or writing anything
    #[arg(name = "-check", section = "Modes", tag = "check")]
    pub check: bool,
    /// run `main` in the interpreter (arguments after `--` go to the program)
    #[arg(name = "-interp", tag = "interp")]
    pub interp: bool,
    /// like -check, then print every file the compile read, one per line: the sources and the files compile-time code opened
    #[arg(name = "-deps", tag = "deps")]
    pub deps: bool,
    /// What `-check`, `-interp` and `-deps` resolve to; the caller sets it after parsing, with
    /// [`Mode::from_flags`].
    #[arg(skip)]
    pub mode: Mode,
    /// The program's source file; the caller sets it after parsing.
    #[arg(skip)]
    pub file: String,
    /// The options `jailint` takes as well: the target, the import folders, `-add`, `-j` and
    /// `--color`.
    #[arg(flatten)]
    pub shared: SharedFlags,
    // `-exe` is the target workspace's `output_executable_name`: it may carry a directory and
    // an extension.
    /// the executable's name; it may include a directory and extension
    /// (`-exe build/app.exe`). A bare name goes in the current directory
    #[arg(
        name = "-exe",
        value = "name",
        needs = "an executable name",
        hint = "file",
        section = "Output (building only)"
    )]
    pub exe: Option<String>,
    // The target workspace's `output_path`.
    /// the directory the executable is written to
    #[arg(
        name = "-output_path",
        value = "dir",
        needs = "a directory",
        hint = "dir"
    )]
    pub output_path: Option<PathBuf>,
    // The target workspace's `intermediate_path`.
    /// the directory object files (and IR or bitcode) are written to, instead of beside the
    /// executable
    #[arg(
        name = "-intermediate_path",
        value = "dir",
        needs = "a directory",
        hint = "dir"
    )]
    pub intermediate_path: Option<PathBuf>,
    // The build's settings as data (`docs/tools/build-profiles.md`); `build_settings` is what
    // they come to with the flags.
    /// the build's settings as a TOML inline table, braces optional (`profile = "release",
    /// opt-level = 2`), which the flags below then change; jacket leaves the braces out because
    /// `AppKit` parses a `{` argument as a property list; `apply_build_profile` from `Extensions/Build_Profile`
    /// gives them to a workspace
    #[arg(
        name = "-build_settings",
        value = "table",
        needs = "a TOML inline table"
    )]
    pub build_settings_text: Option<String>,
    /// The build's settings: `-build_settings` (else `debug`'s values with no profile name), with
    /// the command line's own flags in place of the settings they choose; set by [`Cli::finish`]
    /// and, for the folders, [`Cli::settle_paths`].
    #[arg(skip)]
    pub build_settings: jacket_config::profile::Data,
    // `-o`, `-od` and `-very_debug` each pick a flavor, so they exclude one another.
    /// optimized build (LLVM O2) without stack traces or runtime checks
    #[arg(name = "-o", name = "-optimized", set = Flavor::Optimized, conflict = FLAVOR_CONFLICT)]
    #[arg(name = "-od", name = "-optimized_debug", set = Flavor::OptimizedDebug, conflict = FLAVOR_CONFLICT, help = "lightly optimized build (LLVM O1) that keeps stack traces and checks")]
    #[arg(name = "-very_debug", set = Flavor::VeryDebug, conflict = FLAVOR_CONFLICT, help = "unoptimized build with every runtime check on")]
    pub flavor: Option<Flavor>,
    // `-O0`..`-O3`; `None`: what the metaprogram chose (default: unoptimized).
    /// pick the LLVM optimization level directly
    #[arg(name = "-O0", set = BitcodeOptimization::O0, synopsis = "-O0, -O1, -O2, -O3")]
    #[arg(name = "-O1", set = BitcodeOptimization::O1)]
    #[arg(name = "-O2", set = BitcodeOptimization::O2)]
    #[arg(name = "-O3", set = BitcodeOptimization::O3)]
    pub opt_level: Option<BitcodeOptimization>,
    /// also write the LLVM IR
    #[arg(
        name = "-emit_ir",
        value = "file.ll",
        needs = "a file to write the LLVM IR to",
        hint = "file"
    )]
    pub emit_ir: Option<PathBuf>,
    /// leave out native debug information
    #[arg(name = "-no_debug_info")]
    pub no_debug_info: bool,
    /// leave out stack traces and the bounds, null-pointer, overflow and cast checks, as -o
    /// does, at any optimization level (`-O3 -no_runtime_checks`)
    #[arg(name = "-no_runtime_checks")]
    pub no_runtime_checks: bool,
    /// do not inline procedures
    #[arg(name = "-no_inline")]
    pub no_inline: bool,
    /// generate code as one module instead of several
    #[arg(name = "-no_split")]
    pub no_split: bool,
    /// the code generator: direct (the default for unoptimized builds), llvm (the default for
    /// optimized ones) or cranelift; what the default cannot build goes to llvm
    /// (`crates/jaic-direct/src/lib.rs`, `crates/jaic-cranelift/src/lib.rs`)
    #[arg(
        name = "-backend",
        value = "name",
        needs = "a code generator: llvm, cranelift or direct",
        parse = read_backend
    )]
    pub backend: Option<CodegenBackend>,
    /// the code generator of unoptimized builds when `-backend` names none: what `-backend` takes;
    /// optimized builds stay with llvm (a metaprogram's optimization counts). The test suite
    /// runs with direct this way (`JACKET_TEST_BACKEND`)
    #[arg(
        name = "-unoptimized_backend",
        value = "name",
        needs = "a code generator: llvm, cranelift or direct",
        parse = read_backend
    )]
    pub unoptimized_backend: Option<CodegenBackend>,
    /// `-codegen_units`, `-parse_threads`, `-profile` and the `-dev_*` flags (`tuning.rs`).
    #[arg(flatten)]
    pub tuning: tuning::Tuning,
    /// build a shared library of what `#program_export` marks instead of an executable (it needs
    /// no `main`); name it with `-exe`
    #[arg(name = "-shared", section = "Output (building only)")]
    pub shared_library: bool,
    /// leave the crash handler out of the program
    #[arg(name = "-no_backtrace_on_crash")]
    pub no_backtrace_on_crash: bool,
    /// install the crash handler (a metaprogram's setting wins; -no_backtrace_on_crash overrides)
    #[arg(name = "-backtrace_on_crash")]
    pub backtrace_on_crash: bool,
    /// run the code at compile time, as a `#run` (repeatable)
    #[arg(
        name = "-run",
        synopsis = "-run \"code\"",
        needs = "the code to run at compile time",
        section = "Program"
    )]
    pub run: Vec<String>,
    #[arg(skip)]
    /// Arguments after `-`, for the metaprogram (`compiler_get_command_line`).
    pub command_line: Vec<String>,
    #[arg(skip)]
    /// `-interp` only: arguments after `--`, for the program (`get_command_line_arguments`).
    pub program_args: Vec<String>,
    /// What `-os`, `-cpu` and `-target` select, checked by [`Cli::finish`]; `None`: the host.
    #[arg(skip)]
    pub build_for: Option<Target>,
    /// run the metaprogram plugin module Name. Every argument after it, up
    /// to the next +Name, `-` or `--`, is that plugin's own option.
    /// Module parameters go in the name: '+Check(CHECK_BINDINGS=false)'
    /// (quote it in a shell). With -interp the program they compile is run.
    #[arg(group = "+", synopsis = "+Name", section = "Plugins")]
    pub plugins: Vec<Plugin>,
    /// the rest is for the metaprogram (`compiler_get_command_line`)
    #[arg(rest = "-", until = "--", synopsis = "-")]
    pub after_dash: Option<Vec<String>>,
    /// the rest is for the program (-interp only)
    #[arg(rest = "--", synopsis = "--")]
    pub after_dashes: Option<Vec<String>>,
    /// print the wall time of each phase as `jaic-timing:` lines, for tools
    #[arg(name = "-timings_raw", section = "Diagnostics and output")]
    pub timings_raw: bool,
    /// print each imported module as `cached` or `rerun <reason>`: what a module cache could not serve
    #[arg(name = "-cache_stats", section = "Diagnostics and output")]
    pub cache_stats: bool,
    /// link with this program instead of the one found for the target (also JAIC_LINKER)
    #[arg(
        name = "-linker",
        value = "program",
        needs = "a program",
        hint = "file",
        os,
        section = "Output (building only)"
    )]
    pub linker: Option<OsString>,
    /// the C library folder a cross link uses (also JAIC_SYSROOT)
    #[arg(
        name = "-sysroot",
        value = "dir",
        needs = "a directory",
        hint = "dir",
        os
    )]
    pub sysroot: Option<PathBuf>,
    /// the compiler builtins archive a freestanding link uses (also JAIC_COMPILER_RT)
    #[arg(
        name = "-compiler_rt",
        value = "file",
        needs = "a file",
        hint = "file",
        os
    )]
    pub compiler_rt: Option<PathBuf>,
    /// an argument for the linker; repeat it for each argument. `--gc-sections`, `--no-gc-sections`,
    /// `--entry=SYM`, `-z stack-size=N` and `-rpath` are translated for the linker in use (`/OPT:REF`
    /// for `link.exe`); any other argument reaches it as written
    #[arg(
        name = "-link_arg",
        value = "argument",
        needs = "a linker argument",
        os
    )]
    pub link_args: Vec<OsString>,
    /// address, undefined and/or fuzzer, comma-separated
    #[arg(name = "-sanitize", value = "list", needs = "address, undefined and/or fuzzer, comma-separated", with = add_sanitizer)]
    pub sanitize: Vec<String>,
    /// record line and function coverage (`tools/coverage/report.py`)
    #[arg(name = "-coverage")]
    pub coverage: bool,
    /// after the compile, write the files it read to the file, as -deps lists them
    #[arg(
        name = "-deps_file",
        value = "file",
        needs = "a file name",
        hint = "file"
    )]
    pub deps_file: Option<PathBuf>,
    /// with -check, write one JSON line to the file for each use, in the program's own files, of
    /// a standard library declaration (its module, name, kind and where it is declared and used)
    #[arg(
        name = "-emit_references",
        value = "file",
        needs = "a file name",
        hint = "file"
    )]
    pub emit_references: Option<PathBuf>,
    /// type-check unreferenced module code too
    #[arg(name = "-no_dce", section = "Program")]
    pub no_dce: bool,
    /// type-check unreferenced code of the modules under <dir> too, as of the program's own files
    #[arg(name = "-check_unused_in", value = "dir")]
    pub check_unused_in: Option<PathBuf>,
    /// the file is a module's entry: its `#module_parameters` take their defaults
    #[arg(name = "-module_entry")]
    pub module_entry: bool,
    // Check is not run unless asked for, so there is nothing to turn off.
    /// accepted and ignored: jaic does not run the Check plugin unless asked
    #[arg(name = "-no_check")]
    pub no_check: bool,
    /// set CHECK_BINDINGS=false on a +Check plugin, if there is one
    #[arg(name = "-no_check_bindings")]
    pub no_check_bindings: bool,
    /// (-interp only) do not write what a metaprogram's workspaces ask for
    #[arg(name = "-no_workspace_output", section = "Output (building only)")]
    pub no_workspace_output: bool,
    /// no colour in diagnostics
    #[arg(name = "-no_color", section = "Diagnostics and output")]
    pub no_color: bool,
    /// one `path(line,col): error: message` line per diagnostic
    #[arg(name = "-msvc_format")]
    pub msvc_format: bool,
    // `-A`, `-W` and `-D` as written, in order; `levels` is what they make of each warning.
    /// allow a warning or rule: print nothing (a code, a rule, a category, `compiler`, or `warnings` for all; `jacket explain` lists the codes)
    #[arg(name = "-A", value = "code", needs = "a warning code, a rule or `warnings`", with = store_level, attached)]
    #[arg(name = "-W", value = "code", needs = "a warning code, a rule or `warnings`", with = store_level, attached, help = "warn about a code or rule (the default)")]
    #[arg(name = "-D", value = "code", needs = "a warning code, a rule or `warnings`", with = store_level, attached, help = "deny a warning or rule: print it as an error and fail (`-D warnings` for all)")]
    pub level_flags: Vec<(String, jaic::diagnostics::Level)>,
    /// What `level_flags` make of each warning; the caller sets it after parsing.
    #[arg(skip)]
    pub levels: jaic::diagnostics::Levels,
    /// print nothing but errors (no build status either)
    #[arg(name = "-quiet", alias = "--quiet")]
    pub quiet: bool,
    /// say what is being done
    #[arg(name = "-verbose")]
    pub verbose: bool,
    /// print this help
    #[arg(
        name = "-help",
        alias = "-h",
        alias = "--help",
        synopsis = "-h, -help, --help",
        exit
    )]
    pub help: bool,
    /// print the version
    #[arg(
        name = "-version",
        alias = "-V",
        alias = "--version",
        synopsis = "-V, -version, --version",
        exit
    )]
    pub version: bool,
    /// print the standard library folder jaic uses and exit
    #[arg(name = "-print_stdlib", exit)]
    pub print_stdlib: bool,
    /// print a completion script for bash, zsh or fish, and exit
    #[arg(
        name = "-completions",
        value = "shell",
        needs = "bash, zsh or fish",
        exit
    )]
    pub completions: Option<Shell>,
    /// print the doc comments of the library in <dir> as records, for `jacket test`; -import_dir folders are searched for the modules it imports
    #[arg(name = "-doc_comments", synopsis = "-doc_comments <dir>")]
    pub doc_comments: bool,
    /// print which public declarations of the library in <dir> have docs and an example; -import_dir folders are searched for the modules it imports
    #[arg(name = "-doc_gaps", synopsis = "-doc_gaps <dir>")]
    pub doc_gaps: bool,
    /// print the documentation of the library in <dir> (items, signatures, docs) as JSON, with what its public top-level `#insert`s declare
    /// (compiled once with default module parameters), for `jacket doc`
    #[arg(name = "-doc_model", synopsis = "-doc_model <dir>")]
    pub doc_model: bool,
    /// print every procedure with a body below the folders <dirs> (a path list) as records, and
    /// the line ranges of their `@test` and `@bench` procedures, for `jacket test --coverage`;
    /// `-os` and `-cpu` pick the `#if` branches
    #[arg(name = "-procedures", synopsis = "-procedures <dirs>")]
    pub procedures: bool,
    #[arg(positional)]
    pub positional: Vec<String>,
}

impl Cli {
    /// Check the parsed options against each other and the mode, and apply the ones that
    /// change plugins. `extra` is the first argument after the file. Options that shape the
    /// output (`-exe`, `-O2`, `-emit_ir`, ...) are accepted and ignored by `-check` and
    /// `-interp`, which write none, so one command line serves all three.
    pub fn finish(&mut self, extra: Option<String>) -> Result<(), CliError> {
        if let Some(word) = extra {
            let mut error = if word.ends_with(".jai") {
                CliError::new(format!(
                    "jaic compiles one file, but got `{}` and `{word}`",
                    self.file
                ))
                .help("`#load` or `#import` the others from the first")
            } else {
                CliError::new(format!("unexpected argument `{word}`"))
            };

            if self.mode == Mode::Interp {
                error = error.help(format!(
                    "arguments for the program go after `--`: `{}`",
                    Driver::current().run_with(&jaic::display_path(Path::new(&self.file)), &word)
                ));
            }

            return Err(error);
        }

        if self.no_workspace_output && self.mode != Mode::Interp {
            return Err(
                CliError::new("`-no_workspace_output` only applies to `-interp`").help(
                    if self.mode == Mode::Check {
                        "`-check` never writes workspace output"
                    } else {
                        "a build writes what the workspaces ask for; leave the option out"
                    },
                ),
            );
        }

        if self.opt_level.is_some() && self.flavor.is_some() {
            return Err(CliError::new(
                "`-O0`..`-O3` and `-o`, `-od` or `-very_debug` both set the optimization",
            )
            .help("use one of them"));
        }

        if self.no_runtime_checks && self.flavor == Some(Flavor::VeryDebug) {
            return Err(CliError::new(
                "`-no_runtime_checks` and `-very_debug` contradict each other",
            ));
        }

        // As `-j 0`: no number asked for.
        self.tuning.codegen_units = self.tuning.codegen_units.filter(|&n| n != 0);

        if self.tuning.codegen_units.is_some() && self.backend == Some(CodegenBackend::Direct) {
            return Err(
                CliError::new("`-codegen_units` does not apply to `-backend direct`")
                    .help("`direct` divides its own work; leave the option out"),
            );
        }

        if self.quiet && self.verbose {
            return Err(CliError::new(
                "`-quiet` and `-verbose` contradict each other",
            ));
        }

        self.take_build_settings()?;
        self.build_for =
            self.build_target()
                .map_err(|message| match message.split_once("\nhelp: ") {
                    Some((message, help)) => CliError::new(message).help(help),
                    None => CliError::new(message),
                })?;
        Ok(())
    }

    /// Reads `-build_settings` (or `debug`'s values without it) into [`Cli::build_settings`]. The
    /// command line's flags win, setting
    /// by setting: `-O<n>` and the flavors over `opt-level`, the flavors and `-no_runtime_checks`
    /// over `runtime-checks`, `-no_debug_info` over `debug-info` and `-backend` over `backend`.
    /// The profile's backend holds for the whole build, as `-backend` does. jaic applies nothing
    /// else itself: `apply_build_profile` (`Extensions/Build_Profile`) writes the settings into
    /// a workspace's options, from jaic's settings prelude, the `+Plugin` metaprogram or
    /// from the program's own build metaprogram.
    fn take_build_settings(&mut self) -> Result<(), CliError> {
        use jacket_config::profile::{Backend, Data, OptLevel};

        let mut data = match &self.build_settings_text {
            Some(text) => Data::parse(text).map_err(CliError::new)?,
            None => Data::base(),
        };

        if let Some(level) = self.opt_level.or(self.flavor.map(Flavor::level)) {
            data.opt_level = OptLevel(match level {
                BitcodeOptimization::O1 => 1,
                BitcodeOptimization::O2 => 2,
                BitcodeOptimization::O3 => 3,
                _ => 0,
            });
        }

        if let Some(flavor) = self.flavor {
            data.runtime_checks = flavor != Flavor::Optimized;
        }

        if self.no_runtime_checks {
            data.runtime_checks = false;
        }

        if self.no_debug_info {
            data.debug_info = false;
        }

        match self.backend {
            Some(CodegenBackend::Llvm) => data.backend = Backend::Llvm,
            Some(CodegenBackend::Cranelift) => data.backend = Backend::Cranelift,
            Some(CodegenBackend::Direct) => data.backend = Backend::Direct,
            None => {
                self.backend = match data.backend {
                    Backend::Auto => None,
                    Backend::Llvm => Some(CodegenBackend::Llvm),
                    Backend::Cranelift => Some(CodegenBackend::Cranelift),
                    Backend::Direct => Some(CodegenBackend::Direct),
                };
            }
        }

        self.build_settings = data;
        Ok(())
    }

    /// Puts `-output_path` and `-intermediate_path` into [`Cli::build_settings`], once they are
    /// absolute paths.
    pub fn settle_paths(&mut self) {
        let shown = |p: &PathBuf| p.to_string_lossy().into_owned();

        if let Some(path) = &self.output_path {
            self.build_settings.output_path = Some(shown(path));
        }

        if let Some(path) = &self.intermediate_path {
            self.build_settings.intermediate_path = Some(shown(path));
        }
    }

    /// What to build for, `None` for the host. `-os windows` on another host cross-compiles
    /// with MinGW-w64 (x64 unless `-cpu arm64`); other cross targets need an explicit
    /// `-target`.
    pub fn build_target(&self) -> Result<Option<Target>, String> {
        self.build_target_from(Options::host().os, Options::host().cpu)
    }

    /// Like [`build_target`](Cli::build_target) for a given host, instead of the running one.
    pub fn build_target_from(
        &self,
        host_os: TargetOs,
        host_cpu: TargetCpu,
    ) -> Result<Option<Target>, String> {
        self.shared
            .selection()
            .build_target(host_os, host_cpu, self.mode == Mode::Build)
    }
}
