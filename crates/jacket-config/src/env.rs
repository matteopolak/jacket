//! Every environment variable the Rust tools read, in one table.
//!
//! A variable is declared once in `vars!` below with its name, meaning, default and readers, and
//! is read through its constant (`env::STDLIB.os()`). Nothing else may call `std::env::var` or
//! `var_os`: clippy's `disallowed-methods` (root `clippy.toml`) rejects it outside this module,
//! so a misspelt name cannot silently do nothing. The environment variables page of
//! `docs/reference/tools.md` is generated from [`ALL`] (`tools/generators/generate_reference_docs.py`).
//!
//! The tests keep the table honest: every `"JAIC_*"`, `"JACKET_*"` and `"JAI_*"` string literal in
//! the Rust sources must be a declared name, and names are unique.
//!
//! Every environment variable the Rust tools read is declared once, in `jacket_config::env` (`crates/jacket-config/src/env.rs`). Each entry has the name, the meaning, what happens when the variable is unset, and which programs read it. The reference page is generated from that table.
//!
//! The table lives in `jacket-config` because every tool already depends on it: `jaic`, `jailint`, `jailsp`, `jacket`, the test harnesses and the fuzz harness. `jacket` does not depend on `jaic`.
//!
//! ## Rules for variables
//!
//! - A variable that is set must name something that works. A missing folder (`JAIC_STDLIB`, `JAIC_NATIVE_LIBS`, `LLVM_PREFIX`, `SDKROOT`) or a value that does not parse (`MACOSX_DEPLOYMENT_TARGET`) is an error that names the variable and the fix. The reader never moves on to the next place in its search.
//! - Path-valued variables are resolved once, where they are read. `JACKET_OUTPUT_DIR` is the one relative path that is not taken from the working directory. A relative value is below the checkout the standard library is in. That holds for the `native-libs/` lookup, the test prerequisites and the `--coverage` report alike. `--coverage-out` is taken from the working directory.
//! - The registry covers what the Rust binaries and the installers (`install.sh`, `install.ps1`) read. Stdlib programs and CI scripts read their own variables (`JAI_IO_*`, `JACKET_PG_*`, ...) from Jai and shell code; `JAI_UI_REPORT`, which the GUI tests depend on, is listed too.
//! - Setting a variable (`std::env::set_var`) is not covered by the lint. It is `unsafe` in edition 2024, and each use already carries a safety comment.
//!
//! ## Reading a variable
//!
//! A variable is a constant, read through methods that name the intent:
//!
//! ```rust,ignore
//! use jacket_config::env;
//!
//! let dir = env::STDLIB.non_empty();          // set and not empty
//! let seed = env::SYM_SCRAMBLE.get();          // Option<String>
//! if env::DSYM.is_set() { .. }
//! ```
//! - `get` and `os` return the value.
//! - `non_empty` treats `VAR=` as unset. PowerShell 7.5 passes an empty value for an unset one.
//! - `is_set` asks only whether the variable exists.
//! - `env::lookup(name)` is for code that is handed a name to look up, such as the `env` closure that the colour and status rules take so tests can supply their own. It panics on a name that is not declared.
//! - `env::for_program(name)` is for the one case where the name belongs to the program being compiled (`getenv` in compile-time code).
//!
//! ## Keeping the table complete
//!
//! Two checks keep the table complete:
//!
//! - Clippy's `disallowed-methods` (root `clippy.toml`) rejects `std::env::var`, `var_os`, `vars` and `vars_os` everywhere except `env.rs`, which carries the one `#![allow(clippy::disallowed_methods)]`. The build scripts that read cargo's own variables (`build.rs` of `jaic-cli`, `jai-wasm`, `jacket`, `jaic-native` and `jaic-llvm`) allow it too, because they cannot depend on the crate they build; two call sites in `crates/jaic` do the same with a stated reason.
//! - A test in `env.rs` scans the Rust sources for quoted `"JAIC_*"`, `"JACKET_*"` and `"JAI_*"` names, such as a `Command::env("JAIC_STDLIB", ..)` in a test or a message. It fails on a name that is not declared, so a typo in a place that is not a read still fails.
//!
//! Variables that are not ours (`PATH`, `NO_COLOR`, `CI`, ...) are declared too, in the *Standard variables* group, so the reference page shows everything the tools consult.
#![allow(clippy::disallowed_methods)]

use std::ffi::OsString;

/// A program that reads a variable. `Tests` covers the test harnesses and `Fuzz` the fuzz
/// harness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    /// The compiler, `jaic`.
    Jaic,
    /// The project tool, `jacket`.
    Jacket,
    /// The linter, `jailint`.
    Jailint,
    /// The language server, `jailsp`.
    Jailsp,
    /// The test harnesses.
    Tests,
    /// The fuzz harness.
    Fuzz,
    /// The installers, `install.sh` and `install.ps1`.
    Installer,
    /// A program built with `Extensions/UI`, as it runs.
    UiProgram,
}

impl Reader {
    /// The name the reference page shows.
    pub fn label(self) -> &'static str {
        match self {
            Reader::Jaic => "jaic",
            Reader::Jacket => "jacket",
            Reader::Jailint => "jailint",
            Reader::Jailsp => "jailsp",
            Reader::Tests => "tests",
            Reader::Fuzz => "fuzzing",
            Reader::Installer => "installers",
            Reader::UiProgram => "UI programs",
        }
    }
}

/// Where a variable comes from, which sets its section on the reference page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Set by a user to steer the compiler or the tools.
    Settings,
    /// Set by one tool for another (`jacket` for `jaic`).
    Handoff,
    /// Read by tests, test harnesses and the fuzz harness only.
    Testing,
    /// Not ours: set by the operating system, a shell, CI or a toolchain, and read by us.
    Standard,
}

impl Group {
    /// Every group, in the order the reference page lists them.
    pub const ALL: [Group; 4] = [
        Group::Settings,
        Group::Handoff,
        Group::Testing,
        Group::Standard,
    ];

    /// The section title on the reference page.
    pub fn title(self) -> &'static str {
        match self {
            Group::Settings => "Settings",
            Group::Handoff => "Set by one tool for another",
            Group::Testing => "Tests and fuzzing",
            Group::Standard => "Standard variables",
        }
    }
}

/// One environment variable.
#[derive(Clone, Copy, Debug)]
pub struct Var {
    /// The name in the environment, such as `JAIC_STDLIB`.
    pub name: &'static str,
    /// Which section of the reference page lists it.
    pub group: Group,
    /// What it does, one or two sentences.
    pub summary: &'static str,
    /// What happens when it is unset.
    pub default: &'static str,
    /// The programs that read it.
    pub readers: &'static [Reader],
}

impl Var {
    /// The value, when set and valid Unicode.
    pub fn get(&self) -> Option<String> {
        std::env::var(self.name).ok()
    }

    /// The value, when set.
    pub fn os(&self) -> Option<OsString> {
        std::env::var_os(self.name)
    }

    /// The value, when set and not empty. Shells such as PowerShell 7.5 pass `VAR=''` for an
    /// unset variable, so most settings treat empty as unset.
    pub fn non_empty(&self) -> Option<OsString> {
        self.os().filter(|value| !value.is_empty())
    }

    /// Whether the variable is set to anything, empty included.
    pub fn is_set(&self) -> bool {
        self.os().is_some()
    }
}

macro_rules! vars {
    ($($(#[$meta:meta])* $id:ident {
        name: $name:expr, group: $group:ident, readers: [$($reader:ident),* $(,)?],
        default: $default:literal, summary: $summary:literal $(,)?
    })*) => {
        $(
            // The summaries are prose for the reference page, not Markdown.
            #[allow(clippy::doc_markdown)]
            #[doc = $summary]
            $(#[$meta])*
            pub const $id: Var = Var {
                name: $name,
                group: Group::$group,
                summary: $summary,
                default: $default,
                readers: &[$(Reader::$reader),*],
            };
        )*
        /// Every declared variable, in declaration order.
        pub static ALL: &[Var] = &[$($id),*];
    };
}

vars! {
    UI_REPORT {
        name: "JAI_UI_REPORT", group: Testing, readers: [UiProgram],
        default: "unset: no report",
        summary: "A file a program built with `Extensions/UI` writes its clickable and focusable widgets to, each time it settles; `tools/gui_smoke` reads it.",
    }
    BINDGEN {
        name: "JACKET_BINDGEN", group: Settings, readers: [Jacket],
        default: "the `jaibindgen` beside `jacket`",
        summary: "The compiled bindings generator `jacket dep sync` builds libraries with.",
    }
    LIBCLANG_PREFIX {
        name: "JACKET_LIBCLANG_PREFIX", group: Settings, readers: [Jacket],
        default: "unset: the machine's",
        summary: "The LLVM install whose libclang `jacket` and the bindings generator load, when `LLVM_PREFIX` names none. A packaged toolchain can set it (the Nix package does on macOS): unlike `LLVM_PREFIX` it changes nothing about linking.",
    }
    RECIPES {
        name: "JACKET_RECIPES", group: Settings, readers: [Jacket, Jaic],
        default: "unset: only the recipes jacket ships",
        summary: "A folder of recipe files (`<name>.toml`) that add to or replace the recipes jacket ships.",
    }
    INSTALL_VERSION {
        name: "JAI_VERSION", group: Settings, readers: [Installer],
        default: "unset: the latest release",
        summary: "The release `install.sh` and `install.ps1` install, as `0.46.0` or `v0.46.0`.",
    }
    INSTALL_DIR {
        name: "JAI_INSTALL_DIR", group: Settings, readers: [Installer],
        default: "`~/.local/share/jai` (`install.sh`), `%LOCALAPPDATA%\\Programs\\jai` (`install.ps1`)",
        summary: "Where the installers unpack each version.",
    }
    INSTALL_BIN_DIR {
        name: "JAI_BIN_DIR", group: Settings, readers: [Installer],
        default: "`~/.local/bin`",
        summary: "The folder `install.sh` puts its symlinks to the tools in.",
    }
    INSTALL_BASE_URL {
        name: "JAI_BASE_URL", group: Settings, readers: [Installer],
        default: "the repository's GitHub releases",
        summary: "Where the installers fetch `v<version>/SHA256SUMS` and the archive from, for a mirror or a `file://` folder; it needs `JAI_VERSION`.",
    }
    LIFETIME_MEMORY {
        name: "JAILINT_LIFETIME_MEMORY", group: Settings, readers: [Jailint, Tests],
        default: "No destructive retained-fact profiling.",
        summary: "With the lifetime_memory example and one worker, measure selected lifetime facts separately from all other lint facts after each compiler finishes linting.",
    }
    LIFETIME_STATS {
        name: "JAILINT_LIFETIME_STATS", group: Settings, readers: [Jailint],
        default: "No lifetime coverage counters.",
        summary: "Print per-file body, CFG, candidate and rejection counts for the lifetime rules.",
    }
    REGIONS {
        name: "JAILSP_REGIONS", group: Settings, readers: [Jailsp],
        default: "on (Unix only)",
        summary: "Set to `off` to make the language server allocate each compile from the system allocator instead of its own region, to compare memory use.",
    }
    STDLIB {
        name: "JAIC_STDLIB", group: Settings, readers: [Jaic, Jacket, Jailint, Jailsp, Tests],
        default: "the `stdlib/` next to the executable (through symlinks)",
        summary: "The standard library directory; a relative path is taken from the working directory. `jacket test` also hands it, made absolute, to every `jaic` it starts.",
    }
    PRELUDE {
        name: "JAIC_PRELUDE", group: Settings, readers: [Jaic, Jailint, Jailsp],
        default: "the library's `prelude/module.jai`, else `Preload.jai`",
        summary: "The prelude file to load instead of the library's own, as a path (relative paths are taken from the library root).",
    }
    NATIVE_LIBS {
        name: "JAIC_NATIVE_LIBS", group: Settings, readers: [Jaic],
        default: "`native-libs/<os>-<cpu>` beside the library, else under `target/`",
        summary: "A path list of directories holding the prebuilt third-party native libraries (FreeType, mbedTLS, ...), replacing the default search. A folder that does not exist is an error.",
    }
    LINKER {
        name: "JAIC_LINKER", group: Settings, readers: [Jaic],
        default: "the linker found for the target",
        summary: "The program that links executables and libraries. Empty counts as unset. Also the `-linker` flag.",
    }
    SYSROOT {
        name: "JAIC_SYSROOT", group: Settings, readers: [Jaic],
        default: "the system's cross packages, else the one `jacket toolchain add` fetched",
        summary: "The Linux sysroot a cross build links against, and a runner's `{sysroot}` stands for. Also the `-sysroot` flag.",
    }
    AR {
        name: "JAIC_AR", group: Settings, readers: [Jaic],
        default: "the system `ar`, or `llvm-ar`, a MinGW `ar` or `lib.exe` where that is needed",
        summary: "The program that archives object files into a static library.",
    }
    COMPILER_RT {
        name: "JAIC_COMPILER_RT", group: Settings, readers: [Jaic],
        default: "`lib/clang/<version>/lib/<triple>/libclang_rt.builtins.a` in the build's LLVM",
        summary: "The compiler-rt builtins a freestanding build links: one archive. Also the `-compiler_rt` flag.",
    }
    ANDROID_NDK_HOME {
        name: "ANDROID_NDK_HOME", group: Settings, readers: [Jaic, Jacket],
        default: "`ANDROID_NDK_ROOT`, else no NDK: an Android build stops and says how to get one",
        summary: "The root folder of the Android NDK (the one with `toolchains/llvm`), whose clang and lld link programs built for Android.",
    }
    ANDROID_NDK_ROOT {
        name: "ANDROID_NDK_ROOT", group: Settings, readers: [Jaic, Jacket],
        default: "unset",
        summary: "The older name of `ANDROID_NDK_HOME`, read when that one is not set.",
    }
    ANDROID_HOME {
        name: "ANDROID_HOME", group: Settings, readers: [Jacket],
        default: "`ANDROID_SDK_ROOT`, else no SDK: `jacket build --target android` stops and says how to get one",
        summary: "The Android SDK folder (the one with `build-tools` and `platforms`), whose `aapt2`, `zipalign` and `apksigner` package an APK.",
    }
    ANDROID_SDK_ROOT {
        name: "ANDROID_SDK_ROOT", group: Settings, readers: [Jacket],
        default: "unset",
        summary: "The older name of `ANDROID_HOME`, read when that one is not set.",
    }
    IOS_IDENTITY {
        name: "JACKET_IOS_IDENTITY", group: Settings, readers: [Jacket],
        default: "unset: `jacket build --target ios` stops and says how to name one (the simulator app is signed ad hoc and needs none)",
        summary: "The code-signing identity (a name such as `Apple Development: Your Name (TEAMID)`, or its SHA-1) that signs an app built for an iOS device. Jacket never makes certificates.",
    }
    IOS_PROFILE {
        name: "JACKET_IOS_PROFILE", group: Settings, readers: [Jacket],
        default: "`ios/embedded.mobileprovision` beside `jacket.toml`",
        summary: "The provisioning profile (`.mobileprovision`) an app built for an iOS device carries and is signed with. The profile names the app's bundle identifier, the devices and the entitlements; download it from your Apple developer account.",
    }
    MEMORY_LIMIT {
        name: "JAIC_MEMORY_LIMIT", group: Settings, readers: [Jaic],
        default: "unset: the program's own `malloc` calls stop at the machine's physical memory",
        summary: "Stop with exit status 120 once this much memory is allocated: bytes, or a number with a `K`, `M` or `G` suffix; `0` turns every limit off. Child processes inherit it.",
    }
    MOVE_REALLOC {
        name: "JAIC_MOVE_REALLOC", group: Settings, readers: [Jaic],
        default: "unset: a block grows in place when the allocator can",
        summary: "With the `move-realloc` build feature: make every `realloc` after the first `n` move its block and fill the old one with `0xDD`, to find code that keeps a pointer across a growth. `0` moves them all.",
    }
    TCP_LISTEN {
        name: "JAIC_TCPLISTEN", group: Settings, readers: [Jaic],
        default: "unset: a `-interp -os wasm` run has no sockets",
        summary: "Comma-separated `host:port` addresses a `-interp -os wasm` run listens on. Each becomes a pre-opened socket the program accepts connections from, numbered 3, 4, ... in order, and `LISTEN_FDS` holds how many there are (the convention of wasmtime's `--tcplisten`).",
    }
    DIAGNOSTICS {
        name: "JAIC_DIAGNOSTICS", group: Settings, readers: [Jaic, Jailint],
        default: "by terminal: `unicode` or `ascii` on one, `plain` otherwise",
        summary: "The diagnostic layout: `plain`, `ascii` or `unicode`.",
    }
    PROGRESS {
        name: "JAIC_PROGRESS", group: Settings, readers: [Jaic, Jacket],
        default: "by terminal: a live status line on one, nothing otherwise",
        summary: "The build status lines: `off`, `plain` or `live`, whatever stderr is (`-quiet` still wins).",
    }
    CACHE_DIR {
        name: "JAIC_CACHE_DIR", group: Settings, readers: [Jaic, Jailsp],
        default: "`$XDG_CACHE_HOME/jaic`, else the platform's user cache (`~/Library/Caches/jaic`, `~/.cache/jaic`)",
        summary: "Where `jaic` unpacks the helpers it embeds (the crash runtime). It must be writable; there is no other place. `jailsp` keeps the stdlib index in its `jailsp` folder, and runs without it when the folder cannot be written.",
    }
    BACKEND {
        name: "JAIC_BACKEND", group: Settings, readers: [Jaic],
        default: "the code generation library next to the `jaic` executable",
        summary: "The code generation library (`libjaic_backend`) a release `jaic` opens when a build writes native code.",
    }
    DSYM {
        name: "JAIC_DSYM", group: Settings, readers: [Jaic],
        default: "unset: macOS debug builds keep their object files for the debugger",
        summary: "When set, a macOS debug build writes a `.dSYM` bundle instead of keeping its object files.",
    }
    SYM_SCRAMBLE {
        name: "JAIC_SYM_SCRAMBLE", group: Settings, readers: [Jaic],
        default: "unset",
        summary: "A seed that spreads the interner's symbol numbers apart, so output that depends on them rather than spellings changes (`tools/differential/determinism.py`).",
    }
    ID_SCRAMBLE {
        name: "JAIC_ID_SCRAMBLE", group: Settings, readers: [Jaic],
        default: "unset",
        summary: "The same as `JAIC_SYM_SCRAMBLE`, for AST ids.",
    }
    TYPE_SCRAMBLE {
        name: "JAIC_TYPE_SCRAMBLE", group: Settings, readers: [Jaic],
        default: "unset",
        summary: "A seed that makes the type table leave gaps between the type ids it hands out, so output that depends on type order rather than on the types changes (`tools/differential/determinism.py`).",
    }
    PROC_SCRAMBLE {
        name: "JAIC_PROC_SCRAMBLE", group: Settings, readers: [Jaic],
        default: "unset",
        summary: "A seed that makes the compiler leave gaps between the procedure ids it hands out, so output that depends on procedure order rather than on the procedures changes (`tools/differential/determinism.py`).",
    }
    OUTPUT_DIR {
        name: "JACKET_OUTPUT_DIR", group: Settings, readers: [Jaic, Jacket],
        default: "`target/` in the project",
        summary: "Relocates the build output directory (the `native-libs/` lookup and `jacket test --coverage` reports follow it). A relative path is below the checkout the tools and standard library are in, not the working directory.",
    }
    TARGET {
        name: "JACKET_TARGET", group: Settings, readers: [Jacket],
        default: "this machine's",
        summary: "The target `jacket build`, `check`, `run`, `test` and `bench` build for when the command names none with `--target`, `-os` or `-cpu`: a name under `[target]` in `jacket.toml` or an LLVM triple. On a Windows machine with MinGW-w64 and no Visual Studio, `x86_64-pc-windows-gnu`.",
    }
    TARGET_DIR {
        name: "JACKET_TARGET_DIR", group: Settings, readers: [Jacket],
        default: "`[output] dir`, else `target/` beside `jacket.toml`",
        summary: "The project output folder `jacket build`, `run`, `test`, `bench` and `doc` write to (docs/tools/output-folder.md). A relative path is from the working directory.",
    }
    TARGET_MAX_SIZE {
        name: "JACKET_TARGET_MAX_SIZE", group: Settings, readers: [Jacket],
        default: "`[output] max-size`, else `5 GiB`",
        summary: "The size the output folder is kept under (`5 GiB`, `500 MB`; `0`: no limit). Least recently used entries go first.",
    }
    CHECK_TIME_LIMIT {
        name: "JACKET_CHECK_TIME_LIMIT", group: Settings, readers: [Jailint, Jailsp],
        default: "none",
        summary: "Seconds one program check may take when the linter or language server runs compile-time code (`0`: no limit). CI sets it to `0`.",
    }
    NO_UPDATE_CHECK {
        name: "JACKET_NO_UPDATE_CHECK", group: Settings, readers: [Jacket, Jailsp],
        default: "unset",
        summary: "Any non-empty value stops `jacket` and `jailsp` from looking for a newer release in the background and from telling you about one (docs/tools/update-notice.md).",
    }
    TEST_DEPS_DIR {
        name: "JACKET_TEST_DEPS_DIR", group: Settings, readers: [Jacket],
        default: "`jacket/test-deps` in the user cache folder",
        summary: "The folder where `jacket test` keeps the source files each test program read, which `--changed` consults instead of compiling programs again. Point it at a cached folder in CI.",
    }
    TEST_DLLS {
        name: "JACKET_TEST_DLLS", group: Settings, readers: [Jacket],
        default: "unset",
        summary: "A path list of directories whose `.dll` files `jacket test` links next to each Windows test executable.",
    }
    COVERAGE_FILE {
        name: "JAIC_COVERAGE_FILE", group: Handoff, readers: [Jaic],
        default: "unset: the file is named for the program, in `JAIC_COVERAGE_DIR`",
        summary: "The file a `-interp` run writes its line coverage to.",
    }
    COVERAGE_DIR {
        name: "JAIC_COVERAGE_DIR", group: Handoff, readers: [Jaic],
        default: "the working directory",
        summary: "The directory a `-interp` run writes its line coverage to, one file per program. `jacket test --coverage` sets it.",
    }
    REPORT_EXE {
        name: "JAIC_REPORT_EXE", group: Handoff, readers: [Jaic],
        default: "unset",
        summary: "A file `jaic` appends the absolute path of each executable it writes to. `jacket run` and `jacket test` set it, because a metaprogram picks the name. A file that cannot be written fails the build.",
    }
    DEBUG_TYPES {
        name: "JAIC_DEBUG_TYPES", group: Handoff, readers: [Jaic],
        default: "unset",
        summary: "A folder `jaic` writes the type information of each executable to, for a debugger of the running program. `jacket debug` sets it.",
    }
    DEBUG_TEST_DIR {
        name: "JACKET_DEBUG_TEST_DIR", group: Handoff, readers: [Jacket],
        default: "unset",
        summary: "A folder `jacket test` builds the one selected test into, and describes how to run it in, instead of running it. `jacket debug --test` sets it.",
    }
    DEBUG_ADDRESS_FILE {
        name: "JAIC_DEBUG_ADDRESS_FILE", group: Handoff, readers: [Jaic],
        default: "unset",
        summary: "A file `jaic -debug_compile_time` writes the address and one-time token of its debugger to, as JSON, once it listens. An editor reads it instead of scraping standard error.",
    }
    PROJECT {
        name: "JACKET_PROJECT", group: Handoff, readers: [Jaic],
        default: "the main file's name",
        summary: "The project name `jaic` shows in its header line; `jacket` sets it.",
    }
    DRIVER {
        name: "JACKET_DRIVER", group: Handoff, readers: [Jaic],
        default: "unset: jaic words its suggestions as `jaic` command lines",
        summary: "Set to `jacket` when `jacket` started this `jaic`, so the commands and options `jaic` suggests are the `jacket` ones a user can type. `jacket` sets it.",
    }
    RUN_COMMAND {
        name: "JACKET_RUN_COMMAND", group: Handoff, readers: [Jaic],
        default: "unset",
        summary: "The `jacket run -interp` command line, its words one per line. `jaic` takes `--bin` from it when a build file builds several programs, and repeats it in the choice it asks for. `jacket` sets it.",
    }
    TOOLCHAIN {
        name: "JACKET_TOOLCHAIN", group: Handoff, readers: [Jaic],
        default: "unset",
        summary: "Why this `jaic` is not the usual one (pinned by `jacket.toml`, chosen by an override); `jaic` shows it as a `toolchain` row under its header. `jacket` sets it.",
    }
    SHARED_CASE {
        name: "JACKET_SHARED_CASE", group: Handoff, readers: [Jacket],
        default: "unset",
        summary: "The case a shared test program runs: `jacket test` builds a root's doc examples and golden programs as one program and sets it for each run.",
    }
    TEST_TMPDIR {
        name: "JAIC_TEST_TMPDIR", group: Testing, readers: [Tests],
        default: "the system temporary directory",
        summary: "Where test scratch directories are made.",
    }
    DIGEST_DIR {
        name: "JAIC_DIGEST_DIR", group: Testing, readers: [Tests],
        default: "unset: the sweep test refuses to run",
        summary: "The folder `ide_facts_golden::sweep` writes the editor-fact digests of the examples and compiler regressions to, to compare two builds.",
    }
    REPLACE_BENCH {
        name: "JAIC_REPLACE_BENCH", group: Testing, readers: [Tests],
        default: "unset: the measurement skips",
        summary: "A program's entry file; the ignored test `ide_facts_golden::replace_body_latency` times an editor check of it, then replacing each body of its folder in turn.",
    }
    KEEP_TEST_TMP {
        name: "JAIC_KEEP_TEST_TMP", group: Testing, readers: [Tests],
        default: "unset: scratch directories are removed",
        summary: "When set, test scratch directories are kept after the test.",
    }
    TEST_BINARIES_BUILT {
        name: "JAIC_TEST_BINARIES_BUILT", group: Testing, readers: [Tests],
        default: "unset: a test that needs a binary of the workspace builds it",
        summary: "Set by `tools/dev/dev.py test` when it runs the whole workspace, so that tests use the binaries that run built instead of replacing them while other tests start them.",
    }
    CARGO_BUILD_TARGET {
        name: "CARGO_BUILD_TARGET", group: Testing, readers: [Tests],
        default: "unset: cargo builds for the host",
        summary: "Cargo's own. A test that builds a binary of the workspace reads it, to build it where the run that started the test built.",
    }
    TEST_REQUIRE_TOOLS {
        name: "JACKET_TEST_REQUIRE_TOOLS", group: Testing, readers: [Tests],
        default: "unset: a test whose tool is missing skips",
        summary: "When set, a Rust test whose external tool (a linker, `llvm-pdbutil`, a cross compiler) is missing fails instead of skipping. CI sets it.",
    }
    BUNDLETOOL_JAR {
        name: "BUNDLETOOL_JAR", group: Testing, readers: [Tests],
        default: "`bundletool/bundletool.jar` in `ANDROID_HOME`, else the Android tests that need it skip (fail with `JACKET_TEST_REQUIRE_TOOLS`)",
        summary: "The bundletool jar the Android tests validate the app bundle with (`tools/ci/install_android_sdk.py` installs it).",
    }
    TEST_REQUIRE_DEBUGGERS {
        name: "JACKET_TEST_REQUIRE_DEBUGGERS", group: Testing, readers: [Tests],
        default: "unset: a visualizer test whose debugger is missing skips",
        summary: "When set, the debugger visualizer tests fail instead of skipping when `lldb`, `gdb` or `cdb` is missing or cannot run a program. The CI legs that install the debuggers set it.",
    }
    TEST_CODEGEN_UNITS {
        name: "JACKET_TEST_CODEGEN_UNITS", group: Testing, readers: [Tests],
        default: "unset",
        summary: "Runs the native build tests with the builds LLVM writes divided into N modules.",
    }
    TEST_BINDGEN {
        name: "JACKET_TEST_BINDGEN", group: Testing, readers: [Tests],
        default: "unset: the end-to-end recipe test is not run",
        summary: "A compiled `jaibindgen` (`tools/bindings/generator/jaibindgen.jai`) for the test that fetches, generates and compiles a recipe's library.",
    }
    TEST_BACKEND {
        name: "JACKET_TEST_BACKEND", group: Testing, readers: [Tests],
        default: "unset: each build uses the backend `jaic` chooses",
        summary: "Starts every `jaic` the `jaic-cli` tests run with `-unoptimized_backend NAME`: NAME writes the unoptimized builds whose test names no `-backend`, and optimized ones stay with LLVM. `jaic` itself never reads it. The `direct-default` CI job sets `direct`.",
    }
    TEST_TARGET_ARGS {
        name: "JACKET_TEST_TARGET_ARGS", group: Testing, readers: [Jacket],
        default: "unset: the tests run for the host",
        summary: "Set by `jacket test` for tests of another target: its `-os`, `-cpu` and `-target` options, one per line, name then value. A test that builds a program to start passes them to `jaic`.",
    }
    TEST_RUNNER {
        name: "JACKET_TEST_RUNNER", group: Testing, readers: [Jacket],
        default: "unset: programs start directly",
        summary: "Set by `jacket test --runner`: the runner's words, one per line. A test that starts its own executable puts them before it. Not set for a runner whose words hold `{exe}` or `{args}`.",
    }
    NEEDS {
        name: "JACKET_NEEDS", group: Testing, readers: [Jacket, Tests],
        default: "unset",
        summary: "The capabilities this machine has, as a comma-separated list (`gpu,audio_device,display`): added to `jacket test --needs`, over `[test] needs`, and given to every program `jacket test` runs, so a smoke program that finds a promised device missing fails instead of skipping (`needs_declared` in `Extensions/System`).",
    }
    TEST_CHANGED {
        name: "JACKET_TEST_CHANGED", group: Testing, readers: [Tests],
        default: "unset: the full test catalogue",
        summary: "A JSON list of changed paths for the CI test-selection helper (`tools/ci/select_tests.py`); narrows stdlib tests before partitioning.",
    }
    STDLIB_TARGETS_PART {
        name: "JACKET_STDLIB_TARGETS_PART", group: Testing, readers: [Tests],
        default: "`1/1`",
        summary: "`K/N`: the stdlib-by-target check takes every Nth module and target pair from the Kth, so CI can split it.",
    }
    STDLIB_TARGETS_OS {
        name: "JACKET_STDLIB_TARGETS_OS", group: Testing, readers: [Tests],
        default: "unset: every target",
        summary: "An operating system (`macos`): the stdlib-by-target check takes only its targets, as CI does on a Mac.",
    }
    DATABASE_URL {
        name: "JACKET_DATABASE_URL", group: Testing, readers: [Tests],
        default: "unset: the Postgres tests skip",
        summary: "A PostgreSQL connection URL for the typed-query tests.",
    }
    TEST_REQUIRE_DATABASE {
        name: "JACKET_TEST_REQUIRE_DATABASE", group: Testing, readers: [Tests],
        default: "unset: a Postgres test without `JACKET_DATABASE_URL` skips",
        summary: "When set, a Postgres test fails instead of skipping when `JACKET_DATABASE_URL` is unset or empty. Only the CI job that starts a database sets it.",
    }
    CORPUS_ROOT {
        name: "JAIC_CORPUS_ROOT", group: Testing, readers: [Tests],
        default: "the repository",
        summary: "The checkout whose `corpus/upstream` and `stdlib` the corpus sweep parses.",
    }
    COMPILE_TIME_ENVIRONMENT_TEST {
        name: "JAIC_COMPILE_TIME_ENVIRONMENT_TEST", group: Testing, readers: [Tests],
        default: "unset",
        summary: "A variable the compile-time environment test sets, to check that compile-time code of a 32-bit or big-endian target reads it.",
    }
    CORPUS_STAGE {
        name: "JAIC_CORPUS_STAGE", group: Testing, readers: [Tests],
        default: "`parse`",
        summary: "How far the corpus sweep takes each file.",
    }
    ABI_CROSS {
        name: "JAIC_ABI_CROSS", group: Testing, readers: [Tests],
        default: "unset",
        summary: "Cross targets the C ABI tests also compile for, as a comma list of specs.",
    }
    ABI_CLANG {
        name: "JAIC_ABI_CLANG", group: Testing, readers: [Tests],
        default: "`clang`",
        summary: "The `clang` the C ABI tests compare against.",
    }
    PRELUDE_TEST_CHILD {
        name: "JAIC_PRELUDE_TEST_CHILD", group: Testing, readers: [Tests],
        default: "unset",
        summary: "Marks the child process of the prelude-selection tests, which run themselves again with `JAIC_PRELUDE` set.",
    }
    TEST_FONT_PATH {
        name: "JAIC_TEST_FONT_PATH", group: Testing, readers: [Jacket],
        default: "unset",
        summary: "A font file for stdlib tests that render text; without it they fail, unless they declare `optional(JAIC_TEST_FONT_PATH)`, which skips them.",
    }
    TEST_LIBRARY_MARKER {
        name: "JAIC_TEST_LIBRARY_MARKER", group: Testing, readers: [Tests],
        default: "unset",
        summary: "A file the native-link test's library writes to, to show it was loaded.",
    }
    TEST_STOP_WITH_PARENT_HELPER {
        name: "JAIC_TEST_STOP_WITH_PARENT_HELPER", group: Testing, readers: [Tests],
        default: "unset",
        summary: "Makes a `jaic-toolchain` test run as the program that starts a child and is then killed.",
    }
    WASM_TEST {
        name: "JAIC_WASM_TEST", group: Testing, readers: [Tests],
        default: "unset",
        summary: "A value the WebAssembly test passes to the program, which prints it back.",
    }
    SCALE_SANDBOX_INPUTS {
        name: "JAILSP_SCALE_SANDBOX_INPUTS", group: Testing, readers: [Tests],
        default: "unset",
        summary: "Rejected obsolete upstream scale input selector; it never grants permission to run outside the bench sandbox.",
    }
    ENFORCE_SCALE_BUDGET {
        name: "JAILSP_ENFORCE_SCALE_BUDGET", group: Testing, readers: [Tests],
        default: "unset: a missing corpus skips the test",
        summary: "`1`: the language server scale test fails, instead of skipping, when its upstream corpus is not fetched.",
    }
    TYPING_FUZZ_DUMP {
        name: "TYPING_FUZZ_DUMP", group: Testing, readers: [Tests],
        default: "unset",
        summary: "A directory the typing-session rig writes the failing document to.",
    }
    FUZZ_VERBOSE {
        name: "JAI_FUZZ_VERBOSE", group: Testing, readers: [Fuzz],
        default: "unset",
        summary: "When set, the fuzz harness prints each input it checks.",
    }
    EXPECTED_PRELUDE {
        name: "EXPECTED_PRELUDE", group: Testing, readers: [Tests],
        default: "unset",
        summary: "The prelude the child process of the prelude-selection tests must find, or `missing`.",
    }
    DIFF_STEPS {
        name: "JAI_DIFF_STEPS", group: Testing, readers: [Tests],
        default: "6",
        summary: "How many random edits each seed of the language server differential test makes.",
    }
    DIFF_SEEDS {
        name: "JAI_DIFF_SEEDS", group: Testing, readers: [Tests],
        default: "2",
        summary: "How many seeds the language server differential test runs.",
    }
    DIFF_SEED {
        name: "JAI_DIFF_SEED", group: Testing, readers: [Tests],
        default: "unset",
        summary: "Run the language server differential test with only this seed.",
    }
    IDE_AUDIT_REVISION {
        name: "JAI_IDE_AUDIT_REVISION", group: Testing, readers: [Tests],
        default: "unset",
        summary: "Read at build time: the revision the language server coverage audit stamps into its report.",
    }

    LLDB_DAP {
        name: "JACKET_LLDB_DAP", group: Settings, readers: [Jacket],
        default: "`lldb-dap` on `PATH`, then an LLVM install, then Xcode's",
        summary: "The `lldb-dap` that `jacket debug` controls the program with.",
    }
    PATH {
        name: "PATH", group: Standard, readers: [Jaic, Jacket, Jailsp, Tests],
        default: "the process's",
        summary: "Where tools such as the linker, `clang` and `wasm-ld` are searched for.",
    }
    PATHEXT {
        name: "PATHEXT", group: Standard, readers: [Tests],
        default: "the Windows default",
        summary: "The executable extensions tried when a test looks a tool up on Windows.",
    }
    HOME {
        name: "HOME", group: Standard, readers: [Jaic, Jacket],
        default: "unset",
        summary: "Locates the user cache when neither `JAIC_CACHE_DIR` nor `XDG_CACHE_HOME` is set.",
    }
    XDG_CACHE_HOME {
        name: "XDG_CACHE_HOME", group: Standard, readers: [Jaic, Jacket],
        default: "unset",
        summary: "The user cache root; `jaic` uses its `jaic` folder.",
    }
    LOCALAPPDATA {
        name: "LOCALAPPDATA", group: Standard, readers: [Jacket],
        default: "unset",
        summary: "The Windows user cache root; jacket caches its compiled documentation theme here.",
    }
    CMAKE_GENERATOR {
        name: "CMAKE_GENERATOR", group: Standard, readers: [Jacket],
        default: "CMake's own choice",
        summary: "The build system CMake writes, for a library `jacket dep sync` builds with it.",
    }
    CI {
        name: "CI", group: Standard, readers: [Jaic, Jacket, Jailsp, Tests],
        default: "unset",
        summary: "Set by CI services: the build status lines are plain, no update notice is shown, and a missing test tool fails instead of skipping.",
    }
    NO_COLOR {
        name: "NO_COLOR", group: Standard, readers: [Jaic, Jacket, Jailint],
        default: "unset",
        summary: "Any value turns colour off.",
    }
    FORCE_COLOR {
        name: "FORCE_COLOR", group: Standard, readers: [Jaic, Jailint],
        default: "unset",
        summary: "Anything but `0` turns colour on even when output is not a terminal.",
    }
    CLICOLOR_FORCE {
        name: "CLICOLOR_FORCE", group: Standard, readers: [Jaic, Jailint],
        default: "unset",
        summary: "The same as `FORCE_COLOR`.",
    }
    TERM {
        name: "TERM", group: Standard, readers: [Jaic, Jacket, Jailint],
        default: "unset",
        summary: "`dumb` turns colour, layout characters and the live status line off.",
    }
    CONEMU_ANSI {
        name: "ConEmuANSI", group: Standard, readers: [Jaic, Jacket, Jailint],
        default: "unset",
        summary: "`ON` marks a Windows console that takes ANSI control codes.",
    }
    ANSICON {
        name: "ANSICON", group: Standard, readers: [Jaic, Jacket],
        default: "unset",
        summary: "Set by ANSICON; marks a Windows console that takes ANSI control codes.",
    }
    WT_SESSION {
        name: "WT_SESSION", group: Standard, readers: [Jaic, Jailint],
        default: "unset",
        summary: "Set by Windows Terminal; it gets the Unicode diagnostic layout.",
    }
    LC_ALL {
        name: "LC_ALL", group: Standard, readers: [Jaic, Jailint],
        default: "unset",
        summary: "With `LC_CTYPE` and `LANG`: a UTF-8 locale selects the Unicode diagnostic layout.",
    }
    LC_CTYPE {
        name: "LC_CTYPE", group: Standard, readers: [Jaic, Jailint],
        default: "unset",
        summary: "See `LC_ALL`.",
    }
    LANG {
        name: "LANG", group: Standard, readers: [Jaic, Jailint],
        default: "unset",
        summary: "See `LC_ALL`.",
    }
    COLUMNS {
        name: "COLUMNS", group: Standard, readers: [Jaic],
        default: "the terminal's width",
        summary: "The width the live status line is fitted to.",
    }
    CC {
        name: "CC", group: Standard, readers: [Tests],
        default: "`cc`",
        summary: "The C compiler the native tests build their helper libraries with.",
    }
    LIB {
        name: "LIB", group: Standard, readers: [Jaic],
        default: "found from the Visual Studio and Windows SDK installs",
        summary: "On Windows, the library directories the MSVC linker searches; set by a developer prompt.",
    }
    LIBRARY_PATH {
        name: "LIBRARY_PATH", group: Standard, readers: [Jaic],
        default: "unset",
        summary: "Extra library directories compile-time code may load native libraries from on Windows.",
    }
    PROGRAM_FILES {
        name: "ProgramFiles", group: Standard, readers: [Jaic],
        default: "`C:\\Program Files`",
        summary: "Where Visual Studio and the Windows SDK are looked for.",
    }
    PROGRAM_FILES_X86 {
        name: "ProgramFiles(x86)", group: Standard, readers: [Jaic],
        default: "`C:\\Program Files (x86)`",
        summary: "See `ProgramFiles`.",
    }
    SYSTEM_ROOT {
        name: "SystemRoot", group: Standard, readers: [Jacket],
        default: "unset: on Windows `jacket upgrade` fails and says to set it (Windows sets it for every program)",
        summary: "The Windows folder, whose `System32\\tar.exe` `jacket upgrade` runs.",
    }
    LLVM_SYS_PREFIX {
        name: crate::llvm::SYS_PREFIX_VAR, group: Standard, readers: [Jaic, Jacket],
        default: "unset",
        summary: "The LLVM install jaic is built against; its `bin/` supplies `clang`, `wasm-ld` and the LLVM tools. The name carries the LLVM version (`LLVM_SYS_<major><minor>_PREFIX`). A folder with no `bin/` is an error.",
    }
    LLVM_PREFIX {
        name: "LLVM_PREFIX", group: Standard, readers: [Jaic, Jacket],
        default: "`llvm-config --prefix`, then Homebrew's `llvm@<major>` or `/usr/lib/llvm-<major>`",
        summary: "The LLVM install to use when the `llvm-sys` variable above is unset. CI sets both. A folder with no `bin/` is an error.",
    }
    MACOSX_DEPLOYMENT_TARGET {
        name: "MACOSX_DEPLOYMENT_TARGET", group: Standard, readers: [Jaic, Jacket],
        default: "the SDK's",
        summary: "The macOS version native output targets, and the minimum version jaic passes `ld`. `jacket` builds recipes for it.",
    }
    SDKROOT {
        name: "SDKROOT", group: Standard, readers: [Jaic],
        default: "unset",
        summary: "The macOS SDK native output links against, in place of the selected Xcode's.",
    }
    DEVELOPER_DIR {
        name: "DEVELOPER_DIR", group: Standard, readers: [Jaic],
        default: "`xcode-select -p`",
        summary: "The Xcode installation whose SDK and libclang jaic uses.",
    }
    RUST_BACKTRACE {
        name: "RUST_BACKTRACE", group: Standard, readers: [Jaic],
        default: "unset",
        summary: "When set, an internal compiler error shows the Rust backtrace.",
    }
    GITHUB_TOKEN {
        name: "GITHUB_TOKEN", group: Standard, readers: [Jacket],
        default: "unset",
        summary: "Sent with `jacket upgrade`'s release lookups, which raises GitHub's rate limit.",
    }
    GIT_SSH {
        name: "GIT_SSH", group: Standard, readers: [Jacket],
        default: "unset",
        summary: "Git's own choice of `ssh` program. `jacket dep` leaves SSH as it is when this or `GIT_SSH_COMMAND` is set.",
    }
    GIT_SSH_COMMAND {
        name: "GIT_SSH_COMMAND", group: Standard, readers: [Jacket],
        default: "unset",
        summary: "Git's own `ssh` command. When it is unset `jacket dep` runs `ssh -o BatchMode=yes` (or `core.sshCommand` with it), so a missing key fails instead of prompting.",
    }
    GITLAB_TOKEN {
        name: "GITLAB_TOKEN", group: Standard, readers: [Jacket],
        default: "unset",
        summary: "Sent with `jacket dep`'s release lookups on gitlab.com, which raises its rate limit.",
    }
    FORGE_API {
        name: "JACKET_FORGE_API", group: Testing, readers: [Jacket, Tests],
        default: "each forge's own API host",
        summary: "A base URL (`http://127.0.0.1:8080`) that replaces the API host of every forge `jacket dep` asks for release times.",
    }
    GITHUB_ACTIONS {
        name: "GITHUB_ACTIONS", group: Standard, readers: [Jacket, Tests],
        default: "unset",
        summary: "Set by GitHub Actions: tests that need a capable filesystem stop skipping.",
    }
    INSTA_UPDATE {
        name: "INSTA_UPDATE", group: Standard, readers: [Tests],
        default: "unset",
        summary: "`always` rewrites the test snapshots instead of failing on a difference.",
    }
}

/// Where `JACKET_OUTPUT_DIR` (`value`) points, the one rule every reader shares: unset or empty
/// is `None`, and a relative path is below the checkout `root`, as `tools/repo_output.py` reads it.
///
/// ```
/// use std::path::{Path, PathBuf};
///
/// let root = Path::new("/checkout");
/// assert_eq!(
///     jacket_config::env::output_dir_below(root, Some("out".into())),
///     Some(PathBuf::from("/checkout/out"))
/// );
/// assert_eq!(jacket_config::env::output_dir_below(root, None), None);
/// ```
pub fn output_dir_below(
    root: &std::path::Path,
    value: Option<std::ffi::OsString>,
) -> Option<std::path::PathBuf> {
    value
        .filter(|dir| !dir.is_empty())
        .map(|dir| root.join(dir))
}

/// The declaration of the variable called `name`, or `None` when none is declared.
pub fn find(name: &str) -> Option<&'static Var> {
    ALL.iter().find(|var| var.name == name)
}

/// The value of a declared variable, by name: for code that is handed the name (a lookup passed
/// in so tests can supply their own environment). Panics on a name that is not in [`ALL`].
pub fn lookup(name: &str) -> Option<String> {
    let Some(var) = find(name) else {
        panic!("`{name}` is not declared in jacket_config::env");
    };
    var.get()
}

/// The names to take out of the environment of a build a test starts, given the `environment`
/// the test run has: when its Rust or C flags name a sanitizer, `RUSTFLAGS`, `RUSTDOCFLAGS` and the
/// C flags of a target, and none otherwise. A sanitizer cannot instrument the proc macros of the
/// program the test builds, which a build without `--target` compiles with the same flags, and
/// that program is not what the sanitizer tests. Coverage flags stay: the built program's
/// coverage is wanted.
///
/// ```
/// let sanitized = vec![
///     ("RUSTFLAGS".to_string(), "-Zsanitizer=address".to_string()),
///     ("PATH".to_string(), "/bin".to_string()),
/// ];
/// let coverage = vec![(
///     "RUSTFLAGS".to_string(),
///     "-C instrument-coverage".to_string(),
/// )];
///
/// assert_eq!(
///     jacket_config::env::sanitizer_flags_in(sanitized),
///     ["RUSTFLAGS"]
/// );
/// assert!(jacket_config::env::sanitizer_flags_in(coverage).is_empty());
/// ```
pub fn sanitizer_flags_in(environment: impl IntoIterator<Item = (String, String)>) -> Vec<String> {
    let instrumenting = |name: &str| {
        matches!(
            name,
            "RUSTFLAGS" | "CARGO_ENCODED_RUSTFLAGS" | "RUSTDOCFLAGS" | "CARGO_ENCODED_RUSTDOCFLAGS"
        ) || name.starts_with("CFLAGS_")
            || name.starts_with("CXXFLAGS_")
    };
    let all: Vec<(String, String)> = environment.into_iter().collect();

    if !all
        .iter()
        .any(|(name, value)| instrumenting(name) && value.contains("sanitize"))
    {
        return Vec::new();
    }

    all.into_iter()
        .map(|(name, _)| name)
        .filter(|name| instrumenting(name))
        .collect()
}

/// [`sanitizer_flags_in`] for the environment of this process.
pub fn sanitizer_flags() -> Vec<String> {
    sanitizer_flags_in(std::env::vars())
}

/// The value of a variable a program being compiled asks for (`getenv` in compile-time code):
/// any name.
pub fn for_program(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// [`for_program`] as the bytes the C library gives, whether or not they are UTF-8; `None` for
/// a name no variable can have.
pub fn for_program_bytes(name: &str) -> Option<Vec<u8>> {
    std::env::var_os(name).map(std::ffi::OsString::into_encoded_bytes)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    #[test]
    fn the_output_directory_is_the_one_the_tools_write_to() {
        let root = Path::new("/checkout");

        assert_eq!(output_dir_below(root, None), None);
        assert_eq!(output_dir_below(root, Some("".into())), None);
        assert_eq!(
            output_dir_below(root, Some("/scratch/out".into())),
            Some(std::path::PathBuf::from("/scratch/out"))
        );
        assert_eq!(
            output_dir_below(root, Some("out".into())),
            Some(std::path::PathBuf::from("/checkout/out"))
        );
    }

    #[test]
    fn only_a_sanitizer_run_loses_its_flags() {
        let run = |flags: &str| {
            [
                ("RUSTFLAGS", flags),
                ("CFLAGS_aarch64_apple_darwin", "-fsanitize=thread"),
                ("RUSTDOCFLAGS", "-Zsanitizer=thread"),
                ("PATH", "/bin"),
                ("RUST_BACKTRACE", "1"),
            ]
            .map(|(name, value)| (name.to_string(), value.to_string()))
        };

        assert_eq!(
            sanitizer_flags_in(run("-Zsanitizer=thread -Cdebuginfo=1")),
            ["RUSTFLAGS", "CFLAGS_aarch64_apple_darwin", "RUSTDOCFLAGS"]
        );
        // Coverage flags alone are not a sanitizer, but another variable naming one still is.
        assert_eq!(sanitizer_flags_in(run("-C instrument-coverage")).len(), 3);
        assert!(
            sanitizer_flags_in([(
                "RUSTFLAGS".to_string(),
                "-C instrument-coverage".to_string()
            )])
            .is_empty()
        );
    }

    #[test]
    fn names_are_unique() {
        let mut seen = BTreeSet::new();

        for var in ALL {
            assert!(seen.insert(var.name), "`{}` is declared twice", var.name);
        }
    }

    #[test]
    fn every_variable_says_what_it_is() {
        for var in ALL {
            assert!(!var.readers.is_empty(), "`{}` has no readers", var.name);
            assert!(
                !var.summary.is_empty() && !var.default.is_empty(),
                "`{}`",
                var.name
            );
        }
    }

    fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();

            if path.is_dir() {
                if name != "target" && name != ".git" && name != "node_modules" {
                    rust_files(&path, out);
                }
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }

    /// The quoted `JAIC_*`, `JACKET_*` and `JAI_*` names in `text`, and any name handed straight
    /// to an `env("…")` or `lookup("…")` call, which panics at run time when it is undeclared.
    /// Compile-time `env!("…")` names are skipped.
    fn quoted_names(text: &str) -> Vec<&str> {
        let mut found = Vec::new();

        for (start, _) in text.match_indices('"') {
            let rest = &text[start + 1..];
            let Some(end) = rest.find('"') else {
                continue;
            };
            let word = &rest[..end];
            let before = &text[..start];

            // `env!("X")` reads a build script's `rustc-env` at compile time, and a misspelt
            // name fails the build.
            if before.ends_with("env!(") {
                continue;
            }

            // `.env("X", value)` sets a child's environment, which needs no declaration.
            let read = (before.ends_with("env(") && !before.ends_with(".env("))
                || before.ends_with("lookup(");
            let ours = ["JAIC_", "JACKET_", "JAI_"]
                .iter()
                .any(|prefix| word.starts_with(prefix));
            let shaped = !word.is_empty()
                && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && (read || !word.bytes().any(|b| b.is_ascii_lowercase()));

            if shaped && (read || (ours && word.len() > 5)) {
                found.push(word);
            }
        }

        found
    }

    /// A misspelt name in a `Command::env`, a comparison or a message would do nothing; this
    /// finds it.
    #[test]
    fn every_variable_the_installers_read_is_declared() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

        for script in ["install.sh", "install.ps1"] {
            // What a script sets for other programs needs no declaration.
            let text = std::fs::read_to_string(root.join(script))
                .unwrap()
                .replace("SetEnvironmentVariable('JAI_", "");
            let mut names = BTreeSet::new();

            for word in text.split(|c: char| !(c.is_ascii_uppercase() || c == '_')) {
                if word.starts_with("JAI_") && word.len() > 4 {
                    names.insert(word);
                }
            }

            assert!(!names.is_empty(), "{script} reads no `JAI_*` variable");

            for name in names {
                assert!(
                    find(name).is_some(),
                    "{script} reads `{name}`, which env.rs does not declare"
                );
            }
        }
    }

    #[test]
    fn every_name_in_the_sources_is_declared() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();

        for dir in ["crates", "fuzz"] {
            rust_files(&root.join(dir), &mut files);
        }

        assert!(files.len() > 100, "found only {} sources", files.len());
        let mut unknown = Vec::new();

        for file in files {
            if file.ends_with("jacket-config/src/env.rs") {
                continue;
            }

            let text = std::fs::read_to_string(&file).unwrap_or_default();

            for name in quoted_names(&text) {
                if find(name).is_none() {
                    unknown.push(format!("{}: {name}", file.display()));
                }
            }
        }

        assert!(
            unknown.is_empty(),
            "not declared in env.rs:\n{}",
            unknown.join("\n")
        );
    }
}
