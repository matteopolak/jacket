//! The command line, as clap sees it. `build`, `check`, `run`, `lint`, `fmt`, `lsp` and the raw
//! tool commands are listed here only so `--help` shows them: `main` hands their arguments to
//! the tool before clap parses anything, so no flag of `jaic`, `jailint`, `jaifmt` or `jailsp`
//! is ever interpreted, translated or reordered.
use std::ffi::OsString;

use clap::{Parser, Subcommand};

/// The commands whose arguments belong to a tool.
pub(crate) const TOOL_COMMANDS: [&str; 12] = [
    "build", "check", "run", "debug", "watch", "lint", "fmt", "lsp", "jaic", "jailint", "jailsp",
    "jaifmt",
];

const ABOUT: &str =
    "One front door to the Jai toolchain: compiler, linter, formatter and language server.";

const AFTER_HELP: &str = "\
`jacket` is a drop-in for the tools it fronts. `build`, `check` and `run` take the flags of `jaic`
(single-dash, as in `jacket build -o -exe app main.jai`) and pass them through untouched; `lint`,
`fmt` and `lsp` take those of `jailint`, `jaifmt` and `jailsp`. `jacket build -help` prints the
compiler's own help. What `jacket` adds is the project: with no .jai file named, `build` and
`check` use `[project] entry` from the nearest jacket.toml (else build.jai, first.jai, main.jai,
src/main.jai or module.jai), and `[experimental]` settings become jaic flags unless you pass them.
`--profile NAME` (`--release` for `--profile release`) picks a build profile, `debug` by default;
its settings become jaic flags unless you pass flags that choose them. `--print-profile` prints
the profile's settings instead of building. These three are jacket's and never reach jaic.
When a build writes several programs, `jacket run` lists them and runs none; `--bin NAME` picks one.
`--debug-meta[=stdio|PORT]` starts a debugger session for the compile-time code (the build
script, its metaprogram and every `#run`): jaic prints its address and waits for a client
(docs/tools/debugging-compile-time-code.md). It reaches jaic as `-debug_compile_time`.
`jacket watch` builds again whenever a `.jai` file changes; with `--debug-meta` it keeps one session
across the builds.

A command that is none of these runs `jacket-<command>` from PATH, as `cargo` does.

Configuration is the nearest jacket.toml (docs/tools/jacket.md).";

#[derive(Parser, Debug)]
#[command(name = "jacket", version, about = ABOUT, after_help = AFTER_HELP, disable_help_subcommand = true)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// `jacket clean`.
#[derive(clap::Args, Debug)]
pub(crate) struct CleanArgs {
    /// Print what would be removed and its size, without removing anything
    #[arg(long)]
    pub dry_run: bool,
    /// Also remove `keep/` (bench baselines)
    #[arg(long)]
    pub all: bool,
    /// Only entries of this kind: `out`, `build`, `run` or `keep` (repeatable)
    #[arg(long, value_name = "KIND")]
    pub kind: Vec<String>,
    /// Also remove the caches shared by every project: the jaic cache and jacket's user cache
    /// (test inputs, the doc theme)
    #[arg(long)]
    pub user_cache: bool,
}

#[derive(Subcommand, Debug)]
pub(crate) enum Command {
    /// Compile a program: `jaic <args>`, flags untouched
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Build(Passthrough),
    /// Type-check without writing anything: `jaic -check <args>`
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Check(Passthrough),
    /// Build, then run the program; arguments after `--` go to it (`-interp` runs it in jaic,
    /// `--bin NAME` picks one of several programs)
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Run(RunArgs),
    /// Build the program and debug it: a Debug Adapter Protocol server on the standard streams,
    /// for an editor (needs `lldb-dap`; arguments after `--` go to the program; `--test` debugs
    /// one test, chosen as `jacket test` chooses)
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Debug(RunArgs),
    /// Build, then build again whenever a `.jai` file changes (`--debug-meta` keeps one debugger
    /// session across the builds)
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Watch(Passthrough),
    /// Lint with `jailint` (`--fix`, `-D warnings`, paths)
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Lint(Passthrough),
    /// Format with `jaifmt` (`--check`, paths; the project by default)
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Fmt(Passthrough),
    /// Run the language server over stdio (`jailsp`)
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Lsp(Passthrough),
    /// Create a project in a new directory
    New {
        /// Directory and project name
        name: String,
        /// A library (module.jai) instead of a program
        #[arg(long)]
        lib: bool,
        /// Do not start a git repository (one is started unless the folder is already in one)
        #[arg(long)]
        no_git: bool,
    },
    /// Create a project in the current directory
    Init {
        /// A library (module.jai) instead of a program
        #[arg(long)]
        lib: bool,
        /// Do not start a git repository (one is started unless the folder is already in one)
        #[arg(long)]
        no_git: bool,
    },
    /// Build the tests once, then run each in its own process (`-os`/`-cpu` as in jaic; flags
    /// after `--` go to jaic)
    Test(TestArgs),
    /// Build and measure the `@bench` procedures (optimized by default; the options of `test`
    /// select and build them)
    Bench(BenchArgs),
    /// Build API documentation as a static website
    Doc(DocArgs),
    /// Show the configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Rewrite code written for an older Jai to the current language (prints the diff; `--apply`
    /// writes it)
    Migrate(MigrateArgs),
    /// List the targets `--target` accepts with the linker, libraries and runner each needs, and
    /// check that this machine has them
    Toolchain {
        #[command(subcommand)]
        action: Option<ToolchainAction>,
    },
    /// Manage git dependencies pinned in `jacket.toml`
    Dep {
        #[command(subcommand)]
        action: crate::dep::Action,
    },
    /// Remove the project's output folder (`target/`); `--dry-run` shows what it holds
    Clean(CleanArgs),
    /// Look up the latest release and record it for the update notice; jacket starts it
    /// detached when its cache is old, so the command that found it old need not wait
    #[command(name = "internal-update-check", hide = true)]
    UpdateCheck,
    /// Explain a diagnostic code such as `type-mismatch`; without one, list them all
    Explain {
        /// The code in `error[code]`
        code: Option<String>,
    },
    /// Print the version of jacket and of every tool it fronts
    Version,
    /// Print where the debugger visualizers are and the line that loads each (LLDB, GDB, natvis)
    Debugger,
    /// Print a shell completion script for jacket, or for the flags of `jaic`
    Completions {
        /// The shell to complete in: bash, zsh or fish
        #[arg(value_parser = shell_arg)]
        shell: argdef::Shell,
        /// Whose commands and flags to complete: `jacket`'s own, or `jaic`'s (which `build`, `check`
        /// and `run` take)
        #[arg(long, value_enum, default_value_t = CompletionTool::Jacket)]
        tool: CompletionTool,
    },
    /// Install the latest release over this installation
    Upgrade {
        /// Install this release (`0.22.0` or `v0.22.0`) instead of the latest
        #[arg(long = "version", value_name = "TAG")]
        version: Option<String>,
        /// Only report whether an update exists
        #[arg(long)]
        check: bool,
        /// Do not ask for confirmation
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Run `jaic` with exactly these arguments
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Jaic(Passthrough),
    /// Run `jailint` with exactly these arguments
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Jailint(Passthrough),
    /// Run `jailsp` with exactly these arguments
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Jailsp(Passthrough),
    /// Run `jaifmt` with exactly these arguments
    #[command(disable_help_flag = true, trailing_var_arg = true)]
    Jaifmt(Passthrough),
    #[command(external_subcommand)]
    External(Vec<OsString>),
}

/// `jacket migrate`'s options.
#[derive(clap::Args, Debug)]
pub(crate) struct MigrateArgs {
    /// Files or folders to migrate (default: the project, else the current directory)
    pub paths: Vec<std::path::PathBuf>,
    /// Write the changes; without it nothing is written
    #[arg(long)]
    pub apply: bool,
    /// Run only this migration, even an ambiguous one (repeatable; `--list` names them)
    #[arg(long, value_name = "NAME")]
    pub only: Vec<String>,
    /// List the migrations
    #[arg(long)]
    pub list: bool,
    /// Write files that have uncommitted changes
    #[arg(long)]
    pub allow_dirty: bool,
    /// Write files that are not in a git repository
    #[arg(long)]
    pub allow_no_vcs: bool,
}

/// A shell name as `jacket completions` reads it: bash, zsh or fish.
fn shell_arg(text: &str) -> Result<argdef::Shell, String> {
    use argdef::FromArg;
    argdef::Shell::from_arg("shell", text)
        .map_err(|e| format!("{}; use {}", e.message, argdef::Shell::NAMES))
}

/// Which tool's flags `jacket completions` completes.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CompletionTool {
    Jacket,
    Jaic,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutputFormat {
    Human,
    /// One JSON object per event on standard output
    Json,
}

/// What `--coverage` writes to `--coverage-out`.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CoverageFormat {
    /// lcov's text format, with line counts and procedures
    Lcov,
    /// One self-contained page: modules, files and the source with the count of each line
    Html,
}

/// What a row of the coverage table is.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CoverageBy {
    File,
    /// The nearest folder with a `module.jai`
    Module,
}

#[derive(clap::Args, Clone, Debug)]
pub(crate) struct TestArgs {
    /// Run the tests whose name contains one of these; `test/subtest` runs one subtest
    #[arg(value_name = "FILTER")]
    pub filters: Vec<String>,
    /// Filters are whole names, not parts of names
    #[arg(long)]
    pub exact: bool,
    /// Run the tests a filter expression selects, as `module(Sort) and not kind(property)`; with
    /// FILTERs, the tests both select (predicates: test, module, file, kind, all, none)
    #[arg(short = 'E', long, value_name = "EXPR")]
    pub filter_expr: Option<String>,
    /// Print the tests (and benchmarks) instead of running them
    #[arg(long)]
    pub list: bool,
    /// With `--list`: discover the selected target's compile-time cases instead of the host's
    #[arg(long, requires = "list")]
    pub list_target: bool,
    /// Print the test roots (the folders `[test] paths` expands to, narrowed by the current
    /// directory), one per line, and nothing else
    #[arg(long, conflicts_with_all = ["list", "review", "coverage"])]
    pub roots: bool,
    /// With `--list`: print the source files the test programs read (what `jaic -deps` prints for
    /// each), instead of the tests
    #[arg(long, requires = "list")]
    pub deps: bool,
    /// Run only the tests a change to FILE can affect: those whose programs read it (as
    /// `--list --deps` shows), the tests of a root it adds an unlisted file to, and tests whose
    /// program does not compile. Repeat it for each changed file; it applies before `--partition`
    #[arg(long, value_name = "FILE")]
    pub changed: Vec<std::path::PathBuf>,
    /// Report which lines of the code the tests ran (unit tests, golden programs and doc
    /// examples), and write them as lcov
    #[arg(long, conflicts_with_all = ["list", "review"])]
    pub coverage: bool,
    /// Where `--coverage` writes its report [default: lcov.info or coverage.html
    /// in target/out/coverage]
    #[arg(long, value_name = "FILE", requires = "coverage")]
    pub coverage_out: Option<std::path::PathBuf>,
    /// The report's format
    #[arg(long, value_enum, default_value_t = CoverageFormat::Lcov, requires = "coverage")]
    pub coverage_format: CoverageFormat,
    /// What a row of the printed table is
    #[arg(long, value_enum, default_value_t = CoverageBy::File, requires = "coverage")]
    pub coverage_by: CoverageBy,
    /// Fail when a module (or the total) covers fewer lines than this recorded baseline by more
    /// than `--coverage-margin`
    #[arg(long, value_name = "FILE", requires = "coverage")]
    pub coverage_baseline: Option<std::path::PathBuf>,
    /// Percentage points a module may lose against `--coverage-baseline`
    #[arg(
        long,
        value_name = "POINTS",
        default_value_t = 0.5,
        requires = "coverage"
    )]
    pub coverage_margin: f64,
    /// Record this run's lines per module as a baseline
    #[arg(long, value_name = "FILE", requires = "coverage")]
    pub coverage_record: Option<std::path::PathBuf>,
    /// Add a markdown table of the modules to this file (`$GITHUB_STEP_SUMMARY`)
    #[arg(long, value_name = "FILE", requires = "coverage")]
    pub coverage_summary: Option<std::path::PathBuf>,
    /// Also report the code below this folder (repeatable); by default the test roots and the
    /// folders of `-import_dir`
    #[arg(long, value_name = "DIR", requires = "coverage")]
    pub coverage_include: Vec<std::path::PathBuf>,
    /// Run again whenever a `.jai` file of the tests or the code they import changes
    #[arg(long, conflicts_with_all = ["list", "review"])]
    pub watch: bool,
    /// Tests run at once, as jaic's -j [default: the machine's threads]
    #[arg(short = 'j', long, value_name = "N")]
    pub jobs: Option<usize>,
    /// Seconds before a test without `@timeout` is killed; 0 for no limit [default: 120]
    #[arg(long, value_name = "SECONDS")]
    pub timeout: Option<u64>,
    /// Run a failed test again up to N times; one that then passes is FLAKY
    #[arg(long, value_name = "N")]
    pub retries: Option<u32>,
    /// Start no more tests after the first failure
    #[arg(long)]
    pub fail_fast: bool,
    /// Run every test even when a profile sets `fail-fast`
    #[arg(long, conflicts_with = "fail_fast")]
    pub no_fail_fast: bool,
    /// Show the tests' output as it is written (runs one test at a time)
    #[arg(long)]
    pub no_capture: bool,
    /// Run a root's tests in one process instead of one process each
    #[arg(long)]
    pub no_isolation: bool,
    /// Skip, instead of failing, the tests whose test-driver probe library is missing or does not
    /// build
    #[arg(long)]
    pub allow_missing_prerequisites: bool,
    /// Print only the tests that fail, time out or are flaky, then the summary
    #[arg(short, long)]
    pub quiet: bool,
    /// `human` text, or `json`: one event per line on standard output
    #[arg(long, value_enum, default_value_t = OutputFormat::Human)]
    pub format: OutputFormat,
    /// Also write the results as `JUnit` XML
    #[arg(long, value_name = "FILE")]
    pub junit: Option<std::path::PathBuf>,
    /// Run one part of the tests: `hash:K/N` (by name), `count:K/N` (by position) or `time:K/N`
    /// (parts of about equal time, from `--partition-times`)
    #[arg(long, value_name = "SPEC")]
    pub partition: Option<String>,
    /// A JSON object of seconds per test name, which `--partition time:K/N` balances the parts by
    #[arg(long, value_name = "FILE")]
    pub partition_times: Option<std::path::PathBuf>,
    /// Seconds part K spends on other work, `K=SECONDS`, which `--partition time:K/N` counts before
    /// it deals the tests (repeatable)
    #[arg(long, value_name = "K=SECONDS")]
    pub partition_reserve: Vec<String>,
    /// Run the tests in jaic's interpreter
    #[arg(long)]
    pub interp: bool,
    /// Target OS, as jaic's -os (also spelt `-os`)
    #[arg(long, value_name = "OS", value_parser = ["linux", "windows", "macos", "ios", "wasm", "android"])]
    pub os: Option<String>,
    /// Target CPU, as jaic's -cpu (also spelt `-cpu`)
    #[arg(long, value_name = "CPU", value_parser = parse_cpu)]
    pub cpu: Option<String>,
    /// Command that runs test programs built for another target (`node tools/wasi_run.ts`)
    #[arg(long, value_name = "COMMAND")]
    pub runner: Option<String>,
    /// A `[target.NAME]` of jacket.toml or an LLVM triple: builds for it, and runs the tests
    /// with its runner unless `--runner` is given
    #[arg(long, value_name = "NAME")]
    pub target: Option<String>,
    /// Capabilities this machine has, for tests with `@needs` (`network,gpu`); `JACKET_NEEDS` adds to it
    #[arg(long, value_delimiter = ',', value_name = "LIST")]
    pub needs: Vec<String>,
    /// Build with profile NAME (`debug`, `release`, `bench` or a `[profile.NAME]`), and lay
    /// `[test.profile.NAME]` over `[test]` when there is one [default: debug; bench for `jacket
    /// bench`]
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,
    /// Build with the `release` profile: `--profile release`
    #[arg(long)]
    pub release: bool,
    /// Print the build profile's settings and the jaic flags they become, and run nothing
    #[arg(long)]
    pub print_profile: bool,
    /// Test the `tests/` of these folders instead of the project's
    #[arg(long, value_name = "DIR")]
    pub path: Vec<std::path::PathBuf>,
    /// Run only the doc tests: the `jai` code blocks in a library's doc comments
    #[arg(long, conflicts_with = "no_doc")]
    pub doc: bool,
    /// Only type-check the tests and doc examples, without building or running them: with `--os`,
    /// those for that target from any machine
    #[arg(long)]
    pub check_only: bool,
    /// Leave the doc tests out
    #[arg(long)]
    pub no_doc: bool,
    /// Keep every test's temporary folder (failed tests keep theirs anyway)
    #[arg(long)]
    pub keep_temp: bool,
    /// Write what golden and compile-fail tests printed into the expected output at the end of
    /// their files, and keep the snapshots that differ or are new
    #[arg(long)]
    pub accept: bool,
    /// Write the missing expected diagnostics of compile-fail tests from what the compiler
    /// printed, and change nothing else (missing ones fail otherwise)
    #[arg(long)]
    pub create_missing: bool,
    /// Go through the pending `.snap.new` snapshots one by one (only lists them without a terminal)
    #[arg(long, conflicts_with_all = ["list", "accept"])]
    pub review: bool,
    /// The seed property tests start from [default: random for each run, shown with a failure]
    #[arg(long, value_name = "N")]
    pub seed: Option<u64>,
    /// Flags for jaic, after `--`
    #[arg(last = true, value_name = "FLAGS")]
    pub jaic_args: Vec<String>,
}

/// `jacket doc`: what to document, how the site names itself, and where it will be served from.
#[derive(clap::Args, Clone, Debug)]
pub(crate) struct DocArgs {
    /// Canonical site origin, over `[doc] url`
    #[arg(long, value_name = "URL")]
    pub site_url: Option<String>,
    /// Social preview image URL or file, over `[doc] og_image`
    #[arg(long, value_name = "IMAGE")]
    pub og_image: Option<String>,
    /// A library to document: a module (a folder with `module.jai`) or a folder of modules.
    /// Settings come from `[doc]` in its `jacket.toml` [default: `[doc] path` of the nearest
    /// `jacket.toml`, else that file's folder; the standard library outside a project]
    #[arg(value_name = "PATH")]
    pub path: Option<std::path::PathBuf>,
    /// Document the standard library, from inside a project too
    #[arg(long, conflicts_with = "path")]
    pub stdlib: bool,
    /// Where to write the site [default: `out/doc` in the project's output folder]
    #[arg(long, value_name = "DIR")]
    pub out: Option<std::path::PathBuf>,
    /// Also write the resolved JSON view model (including with --check)
    #[arg(long, value_name = "DIR")]
    pub emit_input: Option<std::path::PathBuf>,
    /// Theme source overrides, over `[doc] theme`; relative to the current directory
    #[arg(long, value_name = "DIR")]
    pub theme: Option<std::path::PathBuf>,
    /// Print time spent building models, views, compiling the theme, rendering and writing
    #[arg(long)]
    pub timings: bool,
    /// The path the site is served under, with the slashes around it (`/docs/jacket/`)
    #[arg(long, value_name = "PATH", default_value = "/")]
    pub base_url: String,
    /// The name in the header and page titles, over `[doc] name` [default: the folder's name]
    #[arg(long, value_name = "NAME")]
    pub name: Option<String>,
    /// The version shown in the header [default: none]
    #[arg(long = "version", id = "doc_version", value_name = "VERSION")]
    pub version: Option<String>,
    /// An SVG or PNG for the header and the page icon, over `[doc] logo` [default: none]
    #[arg(long, value_name = "FILE")]
    pub logo: Option<std::path::PathBuf>,
    /// An SVG or PNG for the page icon alone, over `[doc] icon` [default: the logo]
    #[arg(long, value_name = "FILE")]
    pub icon: Option<std::path::PathBuf>,
    /// The repository's web address, over `[doc] repo`; Source links go to
    /// `<URL>/blob/<ref>/<file>` [default: none, and no Source links]
    #[arg(long, value_name = "URL")]
    pub repo: Option<String>,
    /// A browser compiler bundle you built (`tools/browser/build_scripting_wasm.py --output DIR`)
    /// to copy into the site in place of this jacket's own playground. The examples are then
    /// tested in that compiler under Node, given the library's own modules (an error without
    /// `node`)
    #[arg(long, value_name = "DIR", conflicts_with = "no_playground")]
    pub runtime: Option<std::path::PathBuf>,
    /// Build the site without the playground: the Run buttons and the Playground page say it is
    /// not there, and nothing is downloaded
    #[arg(long)]
    pub no_playground: bool,
    /// Where "open in playground" and the Playground link go, over `[doc] playground`
    /// [default: the site's own playground page]
    #[arg(long, value_name = "URL")]
    pub playground_url: Option<String>,
    /// The tag, branch or commit Source links point at [default: the checkout's commit]
    #[arg(long, value_name = "REF")]
    pub source_ref: Option<String>,
    /// Document only these modules (`String`, `Extensions/Http`); repeatable
    #[arg(long = "module", value_name = "NAME")]
    pub modules: Vec<String>,
    /// Build and check the links without writing the site or running the examples (the commands
    /// of the guides' `console` blocks still run)
    #[arg(long)]
    pub check: bool,
    /// Write what the commands of the guides' `console` blocks printed into the guides, and
    /// their colours beside them
    #[arg(long)]
    pub accept: bool,
    /// Don't run the examples or the guides' `console` blocks. By default each example with a Run
    /// button is run the way the browser runs it (WebAssembly target), each console command is
    /// run, and the build fails when one fails or prints something else
    #[arg(long)]
    pub no_test_examples: bool,
    /// Report broken intra-doc links as warnings instead of failing
    #[arg(long)]
    pub allow_broken_links: bool,
    /// Flags for jaic, after `--`: every compiler run of the build takes them, after the
    /// project's own (`-import_dir` is the useful one)
    #[arg(last = true, value_name = "FLAGS")]
    pub jaic_args: Vec<String>,
}

/// `jacket bench`: the selection and build options of `jacket test`, and how to measure.
#[derive(clap::Args, Clone, Debug)]
pub(crate) struct BenchArgs {
    #[command(flatten)]
    pub test: TestArgs,
    /// Samples per benchmark, over `@samples` [default: 50]
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(2..))]
    pub samples: Option<u32>,
    /// Warm-up per benchmark in milliseconds, at least; it goes on until the time per iteration
    /// is steady [default: 100]
    #[arg(long, value_name = "MS", value_parser = clap::value_parser!(u32).range(1..))]
    pub warmup: Option<u32>,
    /// Time to spend sampling each benchmark in milliseconds, over `@min_time` [default: 1000]
    #[arg(long, value_name = "MS", value_parser = clap::value_parser!(u32).range(1..))]
    pub measure_ms: Option<u32>,
    /// Bootstrap resamples for the confidence intervals and the comparison
    #[arg(long, value_name = "N", default_value_t = 100_000, value_parser = clap::value_parser!(u32).range(100..))]
    pub resamples: u32,
    /// A change smaller than this many percent is noise
    #[arg(long, value_name = "PCT", default_value_t = 2.0)]
    pub noise_threshold: f64,
    /// A change counts when its p-value is below this
    #[arg(long, value_name = "P", default_value_t = 0.05)]
    pub significance: f64,
    /// Write the results to `target/keep/bench-baselines/NAME.json`
    #[arg(long, value_name = "NAME")]
    pub save_baseline: Option<String>,
    /// Compare with the results saved as NAME and show the change per benchmark
    #[arg(long, value_name = "NAME")]
    pub baseline: Option<String>,
    /// Exit 1 when a benchmark regressed (the change is significant and beyond the noise
    /// threshold) by more than PCT percent
    #[arg(long, value_name = "PCT", requires = "baseline")]
    pub max_regression: Option<f64>,
}

/// A CPU name as jaic's `-cpu` takes it, in the spelling the tests use (`x64`, `arm64`).
fn parse_cpu(name: &str) -> Result<String, String> {
    match name {
        "x64" | "x86_64" => Ok("x64".into()),
        "arm64" | "aarch64" => Ok("arm64".into()),
        _ => Err("expected x64 or arm64".into()),
    }
}

/// jaic's single-dash `-os` and `-cpu` (before `--`, also as `-os=linux`) as the `--os` and
/// `--cpu` clap knows.
pub(crate) fn test_args(args: Vec<OsString>) -> Vec<OsString> {
    let mut seen_end = false;

    args.into_iter()
        .map(|arg| {
            seen_end |= arg == "--";
            let Some(text) = arg.to_str().filter(|_| !seen_end) else {
                return arg;
            };

            for name in ["os", "cpu"] {
                if text == format!("-{name}") {
                    return format!("--{name}").into();
                }

                if let Some(value) = text.strip_prefix(&format!("-{name}=")) {
                    return format!("--{name}={value}").into();
                }
            }

            arg
        })
        .collect()
}

/// `jacket run`, as help and completions show it; `run_program` reads the arguments itself.
#[derive(clap::Args, Debug)]
pub(crate) struct RunArgs {
    /// Run the program of this name when the build writes several
    #[arg(long, value_name = "NAME")]
    pub bin: Option<String>,
    #[command(flatten)]
    pub rest: Passthrough,
}

/// Arguments for a tool; clap never reads them.
#[derive(clap::Args, Debug)]
pub(crate) struct Passthrough {
    #[arg(allow_hyphen_values = true, num_args = 0.., value_name = "ARGS")]
    pub args: Vec<OsString>,
}

#[derive(Subcommand, Debug)]
pub(crate) enum ToolchainAction {
    /// Exit with a failure when something a target needs is missing, saying how to get it
    Check {
        /// Also require this program (a runner such as `qemu-system-arm`, or `node`)
        #[arg(long = "tool", value_name = "NAME")]
        tools: Vec<String>,
        /// Targets and triples to check; the machine's own when none is named
        targets: Vec<String>,
    },
    /// Fetch what no package manager provides, into jacket's cache: a Linux target's sysroot
    /// (pinned Debian packages) or a freestanding target's compiler builtins (built with the
    /// installed clang). This is the only command that downloads
    Add {
        /// Targets, boards or triples: `armv7-unknown-linux-gnueabihf`, `thumbv7em-none-eabihf`
        #[arg(required = true)]
        targets: Vec<String>,
    },
    /// Show what the cache holds for each target
    List,
    /// Delete what the cache holds for targets, or all of it
    Remove {
        /// Targets, boards or triples
        targets: Vec<String>,
        /// Delete every target, the downloads and the unpacked sources
        #[arg(long)]
        all: bool,
    },
}

#[derive(Subcommand, Debug)]
pub(crate) enum ConfigAction {
    /// Print the effective configuration
    Show,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jaic_spellings_of_the_target_reach_clap() {
        let args = |words: &[&str]| -> Vec<OsString> { words.iter().map(OsString::from).collect() };
        let got = test_args(args(&[
            "test",
            "-os",
            "wasm",
            "-cpu=arm64",
            "--",
            "-os",
            "x",
        ]));

        assert_eq!(
            got,
            args(&["test", "--os", "wasm", "--cpu=arm64", "--", "-os", "x"])
        );
    }

    #[test]
    fn test_takes_android_as_a_target_os() {
        let parsed = <Cli as clap::Parser>::try_parse_from(["jacket", "test", "--os", "android"])
            .expect("`--os android` parses");

        assert!(
            matches!(parsed.command, Command::Test(ref test) if test.os.as_deref() == Some("android"))
        );
    }

    #[test]
    fn cpu_aliases_are_normalised() {
        assert_eq!(parse_cpu("aarch64").as_deref(), Ok("arm64"));
        assert_eq!(parse_cpu("x86_64").as_deref(), Ok("x64"));
        assert!(parse_cpu("riscv").is_err());
    }
}
