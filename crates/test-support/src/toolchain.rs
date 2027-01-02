//! Finding the external tools tests drive (C compiler, `wasm-ld`, `node`, MinGW), and skipping
//! a test when one is missing.
//!
//! Rust has no runtime "skipped" result, so a test that lacks a tool prints a note and returns:
//!
//! ```ignore
//! let Some(clang) = toolchain::require("clang") else { return };
//! ```
//!
//! Two strengths decide what a missing tool does:
//!
//! - [`require`]: a tool every CI host has. Missing with `JACKET_TEST_REQUIRE_TOOLS` set,
//!   the test fails; otherwise it is skipped.
//! - [`optional`]: a tool only some hosts have (MinGW, `node`, `lld-link`). Missing, it is skipped and never fails.
//!
//! [`buildable`] asks the same question of a whole target: can `jaic` link for it here, with the
//! linker, sysroot and builtins its lookup finds? The answer and the install notes come from
//! `jaic-toolchain`, the code the compiler itself runs.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use jaic_toolchain::builtins::find_builtins;
use jaic_toolchain::linker::{SysrootUse, find_linker, find_sysroot};
use jaic_toolchain::package::{Need, PackageManager};
use jaic_toolchain::{Lookup, Overrides, System};

static SYSTEM: System = System;

/// Whether a missing [`require`]d tool fails the test rather than skipping it: when
/// `JACKET_TEST_REQUIRE_TOOLS` is set.
#[must_use]
pub fn strict() -> bool {
    jacket_config::env::TEST_REQUIRE_TOOLS.is_set()
}

/// The program `name` as the toolchain lookup finds it: `PATH` (and, on Windows, `PATHEXT`),
/// then the places tools hide in.
#[must_use]
pub fn find(name: &str) -> Option<PathBuf> {
    let direct = Path::new(name);

    if direct.components().count() > 1 {
        return direct.is_file().then(|| direct.to_path_buf());
    }

    lookup().which(name)
}

fn lookup() -> Lookup<'static> {
    Lookup::new(&SYSTEM).with_llvm_bins(|| jacket_config::llvm::bin_dirs(None))
}

/// Whether `jaic` can link a program for `triple` on this host. When it cannot, the test skips
/// after printing the note that says how to get the missing tool, or on a [`strict`] host
/// fails with it. A freestanding target also needs its compiler builtins (`jacket toolchain
/// add` builds them).
///
/// ```ignore
/// if !toolchain::buildable("aarch64-none-elf") { return; }
/// ```
///
/// # Panics
/// On a [`strict`] host when something is missing, and when `triple` does not parse.
#[must_use]
pub fn buildable(triple: &str) -> bool {
    let target = jaic::target::Target::parse(triple).unwrap_or_else(|e| panic!("{e}"));

    let lookup = lookup();
    let overrides = Overrides::from_env();
    let mut problems = Vec::new();

    if let Err(missing) = find_linker(&lookup, Some(target), &overrides) {
        problems.push(missing);
    }

    if target.is_freestanding()
        && !target.is_wasm()
        && let Err(missing) = find_builtins(&lookup, target, &overrides)
    {
        problems.push(missing);
    }

    if problems.is_empty() {
        return true;
    }

    let text: Vec<String> = problems
        .iter()
        .map(|m| format!("{}\n{}", m.what, m.notes.join("\n")))
        .collect();
    let text = text.join("\n");

    assert!(!strict(), "cannot build for {triple} on this host:\n{text}");
    skip(&format!("cannot build for {triple}:\n{text}"));
    false
}

/// The `-L` folder to run programs built for Linux `triple` under a user-mode emulator
/// (`qemu-i386 -L <folder> exe`): the override, the system's cross C library or the fetched
/// sysroot. `None` when there is none, as on an x86-64 host that runs 32-bit programs against its
/// own `lib32` libraries.
///
/// ```ignore
/// let mut emulator = Command::new(qemu);
///
/// if let Some(sysroot) = toolchain::emulator_sysroot("i686-unknown-linux-gnu") {
///     emulator.arg("-L").arg(sysroot);
/// }
/// ```
///
/// # Panics
/// When `triple` does not parse or the override is not a folder.
#[must_use]
pub fn emulator_sysroot(triple: &str) -> Option<PathBuf> {
    let target = jaic::target::Target::parse(triple).unwrap_or_else(|e| panic!("{e}"));

    find_sysroot(&lookup(), target, &Overrides::from_env(), SysrootUse::Run)
        .unwrap_or_else(|missing| panic!("{missing}"))
        .map(|found| found.program)
}

/// The words `jaic` reports when the LLVM it links has no backend for the target.
const NO_BACKEND: &str = "has no backend for";

/// Whether the LLVM the `jaic` at `jaic` links has a backend for `triple`, asked of that `jaic`
/// itself by building an empty program for it. Official Windows LLVM releases lack the AVR,
/// `PowerPC` and `SystemZ` backends, so on
/// such a host the test skips, strict or not: no installed tool would help. Call it through
/// [`llvm_has_backend!`](crate::llvm_has_backend), which names the `jaic` of the test crate.
///
/// ```ignore
/// if !test_support::llvm_has_backend!("avr-none-elf") { return; }
/// ```
///
/// # Panics
/// When the scratch directory cannot be written or `jaic` cannot start.
#[must_use]
pub fn llvm_has_backend(jaic: &str, triple: &str) -> bool {
    let dir = crate::tmp::TempDir::new("llvm-backend");

    std::fs::write(dir.join("main.jai"), "main :: () {}\n").unwrap();

    let probe = crate::command::jaic_unflagged(jaic)
        .args(["-backend", "llvm", "main.jai", "-target", triple])
        .args(["-emit_ir", "main.ll", "-exe", "main"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&probe.stderr);

    if !stderr.contains(NO_BACKEND) {
        return true;
    }

    skip(&format!("the LLVM jaic links has no backend for {triple}"));
    false
}

/// [`buildable`], under the name callers that need the builtins used when other freestanding
/// links did not.
#[must_use]
pub fn buildable_with_builtins(triple: &str) -> bool {
    buildable(triple)
}

/// A command that starts the tool `name` as [`find`] resolves it (or by its bare name, for the
/// OS to resolve, when it is not on `PATH`). Check availability first with [`require`] or
/// [`require_all`].
#[must_use]
pub fn command(name: &str) -> Command {
    Command::new(find(name).unwrap_or_else(|| PathBuf::from(name)))
}

/// Records that the current test is skipped, and why.
pub fn skip(reason: &str) {
    eprintln!("skipped: {reason}");
}

/// A prerequisite of the current test (`what`) is missing, and `hint` says how to get it. On a
/// [`strict`] host that fails the test with both; elsewhere it prints the skip and returns, and
/// the test returns after it. Every test that cannot run for a missing tool, built binary or
/// service goes through this, never a bare `return`.
///
/// ```ignore
/// let Some(url) = database_url() else {
///     toolchain::unavailable("a database", "set JACKET_DATABASE_URL");
///     return;
/// };
/// ```
///
/// # Panics
/// On a [`strict`] host.
pub fn unavailable(what: &str, hint: &str) {
    settle(strict(), what, hint);
}

fn settle(must_exist: bool, what: &str, hint: &str) {
    assert!(
        !must_exist,
        "required test prerequisite is missing: {what}\nnote: {hint}"
    );
    skip(&format!("{what}\nnote: {hint}"));
}

/// The tool `name`, or `None` (after a note) when this host lacks it and the test may skip.
/// Panics instead on a [`strict`] host.
#[must_use]
pub fn require(name: &str) -> Option<PathBuf> {
    resolve(name, strict())
}

/// Whether the host has every one of `names` (each checked as with [`require`]; every missing
/// one is reported). A test that needs several tools starts with
/// `if !toolchain::require_all(&["clang", "llvm-objdump"]) { return; }`.
#[must_use]
pub fn require_all(names: &[&str]) -> bool {
    names.iter().filter(|name| require(name).is_none()).count() == 0
}

/// The tool `name` from the pinned LLVM (`jacket_config::llvm::bin_dirs`), not the first one on
/// `PATH`, for tests that read what an older LLVM's tools do not know (`llvm-readobj` and
/// `llvm-pdbutil` on recent `CodeView` records). `None` after a note when that LLVM is not
/// installed; panics instead on a [`strict`] host.
#[must_use]
pub fn require_pinned_llvm(name: &str) -> Option<PathBuf> {
    let found = jacket_config::llvm::find(name, None);

    if found.is_none() {
        let note = format!(
            "install LLVM {} and point `LLVM_PREFIX` at it",
            jacket_config::llvm::MAJOR
        );

        unavailable(
            &format!("`{name}` from the pinned LLVM is not installed"),
            &note,
        );
    }

    found
}

/// The debugger `name` (`lldb`, `gdb`, `cdb`), or `None` after a note saying how to install
/// it. Fails the test instead when `JACKET_TEST_REQUIRE_DEBUGGERS` is set, as on the CI legs that
/// install the debuggers.
#[must_use]
pub fn debugger(name: &str) -> Option<PathBuf> {
    resolve(name, debuggers_required())
}

/// Whether a missing or unusable debugger fails a visualizer test: `JACKET_TEST_REQUIRE_DEBUGGERS`.
#[must_use]
pub fn debuggers_required() -> bool {
    jacket_config::env::TEST_REQUIRE_DEBUGGERS.is_set()
}

/// Skips, or on a leg with [`debuggers_required`] fails, a test whose debugger is missing or
/// cannot run a program here.
///
/// # Panics
/// When `JACKET_TEST_REQUIRE_DEBUGGERS` is set.
pub fn debugger_unavailable(what: &str, hint: &str) {
    settle(debuggers_required(), what, hint);
}

/// The connection URL of the test database, `JACKET_DATABASE_URL`, or `None` (after a note) when
/// it is unset or empty and the test may skip. Fails the test instead when
/// `JACKET_TEST_REQUIRE_DATABASE` is set, as in the CI job that starts a database: a lost
/// variable there must not turn the Postgres tests into passes.
///
/// ```ignore
/// let Some(url) = toolchain::database_url() else { return };
/// ```
///
/// # Panics
/// When the URL is missing and the database is required.
#[must_use]
pub fn database_url() -> Option<String> {
    database_url_or_note(
        jacket_config::env::DATABASE_URL.get(),
        jacket_config::env::TEST_REQUIRE_DATABASE.is_set(),
    )
}

fn database_url_or_note(url: Option<String>, required: bool) -> Option<String> {
    let url = url.filter(|url| !url.is_empty());

    if url.is_none() {
        settle(
            required,
            "a Postgres database",
            "set JACKET_DATABASE_URL to a database holding stdlib/Extensions/Postgres/tests/typed/schema.sql",
        );
    }

    url
}

/// The tool `name`, or `None` (after a note) when this host lacks it. Never fails the test.
#[must_use]
pub fn optional(name: &str) -> Option<PathBuf> {
    resolve(name, false)
}

fn resolve(name: &str, must_exist: bool) -> Option<PathBuf> {
    let found = find(name).filter(|path| name != "node" || node_is_new_enough(path, must_exist));

    if found.is_none() {
        let lookup = lookup();
        let note = Need::for_program(name).note(lookup.host.os(), PackageManager::detect(&lookup));

        settle(must_exist, &format!("`{name}` is not installed"), &note);
    }

    found
}

/// The up-to-date `jaic` of the target directory and profile this test was built in.
///
/// Cargo builds only the package under test, so a `jaic` left in the target directory may be
/// older than its sources. This runs `cargo build -p jaic-cli --bin jaic` for that directory and
/// profile (once per test process; a current build is a no-op) and returns the result.
///
/// # Panics
///
/// When the build fails, naming the command.
#[must_use]
pub fn built_jaic() -> PathBuf {
    workspace_bin("jaic-cli", "jaic")
}

/// A [`built_jaic`] that stays as it is while the test runs: another test run that rebuilds
/// `jaic` puts a new file in its place, and what compares the file's size and time (the
/// compile-time services) would see it change. A hard link keeps the file this process started
/// with, and unlike a copy is never open for writing when it is run.
///
/// # Panics
///
/// When the build or the link fails.
#[must_use]
pub fn private_jaic() -> PathBuf {
    static LINK: OnceLock<PathBuf> = OnceLock::new();

    LINK.get_or_init(|| {
        let built = built_jaic();
        let meta = std::fs::metadata(&built).expect("the built jaic");
        let stamp = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |t| t.as_nanos());
        let all = profile_dir().join("test-jaic");
        let dir = all.join(format!("{stamp}-{}", meta.len()));

        // Links to builds no run of the last day started with.
        for old in std::fs::read_dir(&all).into_iter().flatten().flatten() {
            let age = old.metadata().and_then(|m| m.modified()).ok();
            let age = age.and_then(|t| t.elapsed().ok());

            if old.path() != dir && age.is_some_and(|a| a.as_secs() > 24 * 60 * 60) {
                let _ = std::fs::remove_dir_all(old.path());
            }
        }

        let link = dir.join(built.file_name().expect("jaic has a file name"));

        std::fs::create_dir_all(&dir).expect("a folder for the test's jaic");

        match std::fs::hard_link(&built, &link) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                panic!("cannot link {} to {}: {e}", link.display(), built.display())
            }
            _ => link,
        }
    })
    .clone()
}

/// The `jaic` for the `jacket` test executable `jacket`; see [`built_jaic`].
///
/// # Panics
///
/// When the build fails, naming the command.
#[must_use]
pub fn paired_jaic(_jacket: &Path) -> PathBuf {
    built_jaic()
}

/// The profile folder of the cargo target directory this test was built in.
fn profile_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("the test executable");

    profile_dir_of(&exe)
        .unwrap_or_else(|| panic!("{} is not inside a cargo target directory", exe.display()))
}

/// The profile folder (`<target>/debug`) a test executable is below: the parent of the nearest
/// `deps` folder (where cargo puts it) or `build` folder (where a build script's output goes, and
/// where an archived test run unpacks it). Nothing else of the layout need exist: an archive
/// holds no `CACHEDIR.TAG` and no dependencies.
fn profile_dir_of(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|dir| {
            matches!(
                dir.file_name().and_then(|name| name.to_str()),
                Some("deps" | "build")
            )
        })
        .and_then(Path::parent)
        .map(Path::to_path_buf)
}

/// `command`, about to build a program for a test, without the sanitizer flags of this test run.
fn unsanitized(command: &mut Command) -> &mut Command {
    for name in jacket_config::env::sanitizer_flags() {
        command.env_remove(name);
    }

    command
}

/// The `jaifmt` of this checkout, `<target directory>/jaifmt`, built the way `dev.py` builds it:
/// `python3 tools/dev/dev.py ensure-jaifmt` rebuilds it when `jaic` or its sources are newer or
/// it came from another checkout (once per test process). Never one from `PATH`.
///
/// # Panics
///
/// When the build fails or the file is missing afterwards, naming the command.
#[must_use]
pub fn built_jaifmt() -> PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();

    BUILT
        .get_or_init(|| {
            let target = profile_dir()
                .parent()
                .expect("the profile folder is in the target directory")
                .to_path_buf();
            let root = crate::repo::root();
            let python = if cfg!(windows) {
                "python"
            } else {
                "python3"
            };
            let command = format!(
                "CARGO_TARGET_DIR={} {python} tools/dev/dev.py ensure-jaifmt",
                target.display()
            );
            // The tests run in separate processes: one builds while the others wait.
            let lock = std::fs::File::create(target.join("jaifmt.lock"))
                .unwrap_or_else(|e| panic!("cannot make the lock for `{command}`: {e}"));

            lock.lock().expect("lock jaifmt.lock");
            let status =
                unsanitized(Command::new(python).args(["tools/dev/dev.py", "ensure-jaifmt"]))
                    .current_dir(&root)
                    .env("CARGO_TARGET_DIR", &target)
                    .status()
                    .unwrap_or_else(|e| panic!("cannot run `{command}`: {e}"));

            assert!(
                status.success(),
                "`{command}` failed (run it in {})",
                root.display()
            );
            let path = target.join(format!("jaifmt{}", std::env::consts::EXE_SUFFIX));

            assert!(
                path.is_file(),
                "`{command}` did not make {}",
                path.display()
            );
            path
        })
        .clone()
}

/// The binary `bin` of workspace package `package`, built into the target directory and profile
/// of the running test (once per process). Use this for a binary of another package, which
/// `cargo test` does not build.
///
/// # Panics
///
/// When the build fails or the binary is missing afterwards, naming the command.
#[must_use]
pub fn workspace_bin(package: &str, bin: &str) -> PathBuf {
    static BUILT: std::sync::Mutex<Vec<(String, PathBuf)>> = std::sync::Mutex::new(Vec::new());

    let mut built = BUILT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    if let Some((_, path)) = built.iter().find(|(name, _)| name == bin) {
        return path.clone();
    }

    let path = build_workspace_bin(package, bin);

    built.push((bin.to_string(), path.clone()));
    path
}

/// Runs `cargo build` for the binary `bin` of `package` in the target directory and profile of
/// the running test and returns its path.
fn build_workspace_bin(package: &str, bin: &str) -> PathBuf {
    let file_name = format!("{bin}{}", std::env::consts::EXE_SUFFIX);
    let declared = jacket_config::env::TEST_BINARIES_BUILT
        .non_empty()
        .is_some()
        && jacket_config::env::sanitizer_flags().is_empty();

    if let Some(built) = built_by_the_run(&profile_dir(), &file_name, declared) {
        return built;
    }

    workspace_file(package, &["--bin", bin], &file_name)
}

/// The binary `file_name` of `profile_dir`, when the run that started the tests `declared` it
/// built the whole workspace. Building it again for one package resolves other features, so cargo
/// would replace the file while other test processes start it.
fn built_by_the_run(profile_dir: &Path, file_name: &str, declared: bool) -> Option<PathBuf> {
    Some(profile_dir.join(file_name)).filter(|file| declared && file.is_file())
}

/// The file `file_name` that `cargo build -p package <args>` writes in the target directory and
/// profile of the running test, built now. Test processes that run at once take turns on a lock
/// file in the target directory, and a build that is up to date leaves the file as it was.
///
/// A run with `CARGO_BUILD_TARGET` set keeps its files in a folder per triple, and this build
/// goes to the same one, so it uses what the run already built.
///
/// ```no_run
/// let library =
///     test_support::toolchain::workspace_file("jaic-backend", &[], "libjaic_backend.so");
/// ```
///
/// # Panics
///
/// When the build fails or reports no such file, naming the command.
#[must_use]
pub fn workspace_file(package: &str, args: &[&str], file_name: &str) -> PathBuf {
    let profile_dir = profile_dir();
    let target = target_directory(&profile_dir, jacket_config::env::CARGO_BUILD_TARGET.get());
    let folder = profile_dir
        .file_name()
        .and_then(|name| name.to_str())
        .expect("profile name");
    let profile = if folder == "debug" {
        "dev"
    } else {
        folder
    };

    cargo_build(
        &crate::repo::root(),
        &target,
        profile,
        package,
        args,
        file_name,
    )
}

/// What to give `cargo build --target-dir` for its files to land in `profile_dir`. With
/// `CARGO_BUILD_TARGET` set to `build_target`, cargo adds that folder to the directory itself.
fn target_directory(profile_dir: &Path, build_target: Option<String>) -> PathBuf {
    let parent = profile_dir
        .parent()
        .expect("the profile folder is in the target directory");
    let added = build_target.is_some_and(|triple| parent.ends_with(triple));

    match parent.parent() {
        Some(above) if added => above.to_path_buf(),
        _ => parent.to_path_buf(),
    }
}

/// `cargo build` of `package` in the workspace at `workspace`, into `target`, and the file
/// `file_name` it reports.
fn cargo_build(
    workspace: &Path,
    target: &Path,
    profile: &str,
    package: &str,
    args: &[&str],
    file_name: &str,
) -> PathBuf {
    let command = format!(
        "cargo build --locked -p {package} {} --profile {profile} --target-dir {}",
        args.join(" "),
        target.display()
    );

    std::fs::create_dir_all(target)
        .unwrap_or_else(|e| panic!("cannot make {}: {e}", target.display()));

    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(target.join(".workspace-bin.lock"))
        .unwrap_or_else(|e| panic!("cannot open the build lock in {}: {e}", target.display()));

    lock.lock()
        .unwrap_or_else(|e| panic!("cannot take the build lock in {}: {e}", target.display()));

    let output = unsanitized(Command::new("cargo").args([
        "build",
        "--quiet",
        "--locked",
        "--message-format=json-render-diagnostics",
        "-p",
        package,
        "--profile",
        profile,
    ]))
    .args(args)
    .arg("--target-dir")
    .arg(target)
    .current_dir(workspace)
    .stderr(std::process::Stdio::inherit())
    .output()
    .unwrap_or_else(|e| panic!("cannot run `{command}`: {e}"));

    assert!(output.status.success(), "`{command}` failed");
    let path = artifact_named(&String::from_utf8_lossy(&output.stdout), file_name)
        .unwrap_or_else(|| panic!("`{command}` did not report a `{file_name}`"));

    assert!(
        path.is_file(),
        "`{command}` did not make {}",
        path.display()
    );
    path
}

/// The file called `file_name` among those cargo's JSON `messages` report as built.
fn artifact_named(messages: &str, file_name: &str) -> Option<PathBuf> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-artifact")
        .filter_map(|message| message["filenames"].as_array().cloned())
        .flatten()
        .filter_map(|file| file.as_str().map(PathBuf::from))
        .find(|path| path.file_name().is_some_and(|name| name == file_name))
}

/// The C compiler for host builds: `CC`, else `clang` on Windows (MSVC hosts have no `cc`)
/// and `cc` elsewhere.
#[must_use]
pub fn host_cc() -> Option<PathBuf> {
    if let Some(cc) = jacket_config::env::CC.os().filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(cc));
    }

    require(if cfg!(windows) {
        "clang"
    } else {
        "cc"
    })
}

/// `clang`, which tests that need its flags (`-dynamiclib`, `--target`) ask for by name.
#[must_use]
pub fn clang() -> Option<PathBuf> {
    require("clang")
}

/// Builds the C `source` into the shared library `dir/<prefix><name><suffix>` for this host
/// (`libname.dylib`, `libname.so`, `name.dll`) with clang, warnings as errors, and returns its
/// path. `None` (after a note) when clang is missing and the test may skip.
///
/// # Panics
/// When the compilation fails.
#[must_use]
pub fn build_shared_library(source: &Path, dir: &Path, name: &str) -> Option<PathBuf> {
    let clang = clang()?;
    let library = dir.join(format!(
        "{}{name}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    let mut command = Command::new(clang);

    command.args(["-std=c11", "-Wall", "-Wextra", "-Werror"]);
    command.arg(if cfg!(target_os = "macos") {
        "-dynamiclib"
    } else {
        "-shared"
    });

    if !cfg!(windows) {
        command.arg("-fPIC");
    }

    crate::process::run(command.arg(source).arg("-o").arg(&library));
    Some(library)
}

/// The LLVM program `name` (`clang`, `wasm-ld`) as `jaic` finds it: the pinned LLVM, Homebrew's
/// `lld` kegs, then `PATH`.
///
/// # Errors
/// What to install, when no place has it. Never a skip.
pub fn llvm_tool(name: &str) -> Result<PathBuf, String> {
    let lookup = lookup();

    lookup.llvm_tool(name).ok_or_else(|| {
        let need = if name.contains("lld") {
            Need::Lld
        } else {
            Need::for_program(name)
        };

        format!(
            "`{name}` is needed and not installed\nnote: {}",
            need.note(lookup.host.os(), PackageManager::detect(&lookup))
        )
    })
}

/// The functions the executable `exe` defines, by address, as the symbol table spells their
/// names (with Mach-O's leading underscore). A Windows executable has no symbol table, so its
/// functions come from the procedure records of the `.pdb` beside it (`exe` built with debug
/// information, which is the default).
///
/// # Panics
/// When the LLVM tool that lists them is not installed or cannot read `exe` (on Windows, its
/// `.pdb`).
#[must_use]
pub fn function_symbols(exe: &Path) -> Vec<String> {
    if cfg!(windows) {
        let pdbutil = llvm_tool("llvm-pdbutil").unwrap_or_else(|e| panic!("{e}"));
        let pdb = exe.with_extension("pdb");
        let dump = Command::new(&pdbutil)
            .args(["dump", "--symbols"])
            .arg(&pdb)
            .output()
            .expect("llvm-pdbutil runs");

        assert!(
            dump.status.success(),
            "llvm-pdbutil cannot read {}: {}",
            pdb.display(),
            String::from_utf8_lossy(&dump.stderr)
        );

        return pdb_function_names(&String::from_utf8_lossy(&dump.stdout));
    }

    defined_symbols(exe)
        .into_iter()
        .filter(|(kind, _)| matches!(kind.as_str(), "t" | "T"))
        .map(|(_, name)| name)
        .collect()
}

/// What `llvm-nm` lists of the symbols `exe` defines, by address: the letter of each one's kind
/// and its name.
fn defined_symbols(exe: &Path) -> Vec<(String, String)> {
    let nm = llvm_tool("llvm-nm").unwrap_or_else(|e| panic!("{e}"));
    let listed = Command::new(&nm)
        .args(["--numeric-sort", "--defined-only"])
        .arg(exe)
        .output()
        .expect("llvm-nm runs");

    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(
            |line| match line.split_whitespace().collect::<Vec<_>>()[..] {
                [_, kind, name] => Some((kind.to_string(), name.to_string())),
                _ => None,
            },
        )
        .collect()
}

/// The functions and data the executable `exe` defines, by address, as its symbol table spells
/// them. Not for Windows, whose executables have none.
///
/// # Panics
/// When `llvm-nm` is not installed.
#[must_use]
pub fn symbols(exe: &Path) -> Vec<String> {
    defined_symbols(exe)
        .into_iter()
        .map(|(_, name)| name)
        .collect()
}

/// The procedures in the output of `llvm-pdbutil dump --symbols`, by address.
///
/// Each is an `S_GPROC32` or `S_LPROC32` record with the function's name between backticks, and
/// `addr = SEGMENT:OFFSET` on the line after it.
fn pdb_function_names(dump: &str) -> Vec<String> {
    let mut found: Vec<(u32, u32, String)> = Vec::new();
    let mut pending: Option<String> = None;

    for line in dump.lines() {
        if let Some((_, record)) = line.split_once("| ")
            && (record.starts_with("S_GPROC32 ") || record.starts_with("S_LPROC32 "))
        {
            pending = record
                .split_once('`')
                .and_then(|(_, rest)| rest.rsplit_once('`'))
                .map(|(name, _)| name.to_string());

            continue;
        }

        if let Some(name) = pending.take_if(|_| line.contains("addr = "))
            && let Some((_, rest)) = line.split_once("addr = ")
            && let Some((segment, rest)) = rest.split_once(':')
            && let (Ok(segment), Some(offset)) = (
                u32::from_str_radix(segment, 16),
                rest.split(|c: char| !c.is_ascii_hexdigit()).next(),
            )
            && let Ok(offset) = u32::from_str_radix(offset, 16)
        {
            found.push((segment, offset, name));
        }
    }

    found.sort();
    found.into_iter().map(|(_, _, name)| name).collect()
}

/// `wasm-ld`, the linker for WebAssembly objects.
#[must_use]
pub fn wasm_ld() -> Option<PathBuf> {
    require("wasm-ld")
}

/// The MinGW-w64 GCC that links Windows executables from other hosts.
#[must_use]
pub fn mingw_gcc() -> Option<PathBuf> {
    optional("x86_64-w64-mingw32-gcc")
}

/// The oldest `node` that runs the WebAssembly modules from jaic: they use 64-bit tables and
/// memories (Memory64), which `node` has from 24.
const NODE_MIN_MAJOR: u32 = 24;

/// The major version of the `node` at `node`, when it runs.
fn node_major(node: &Path) -> Option<u32> {
    let output = Command::new(node).arg("--version").output().ok()?;
    parse_node_major(&String::from_utf8_lossy(&output.stdout))
}

/// Whether the `node` at `path` is [`NODE_MIN_MAJOR`] or newer. When it is not, prints how to
/// get one and returns false, or panics with the same note when `must_exist`.
fn node_is_new_enough(path: &Path, must_exist: bool) -> bool {
    let major = node_major(path);

    if major.is_some_and(|m| m >= NODE_MIN_MAJOR) {
        return true;
    }

    let found = major.map_or_else(
        || "a `node` that does not run".to_string(),
        |m| format!("node {m}"),
    );
    let note = format!(
        "{found} cannot run jaic's WebAssembly modules, which need node {NODE_MIN_MAJOR} or newer\nnote: install node {NODE_MIN_MAJOR} (`nvm install {NODE_MIN_MAJOR}`, or https://nodejs.org) and put it first on `PATH`"
    );

    assert!(!must_exist, "required test tool `node` is too old\n{note}");
    skip(&note);
    false
}

fn parse_node_major(version: &str) -> Option<u32> {
    version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()?
        .parse()
        .ok()
}

/// `node` as a command to add a script and arguments to. `None` after a note when node is
/// missing or older than node 24, which the WebAssembly modules from jaic need; see [`optional`].
#[must_use]
pub fn node() -> Option<Command> {
    let mut command = Command::new(optional("node")?);

    command.arg("--no-warnings");

    Some(command)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_binary_the_run_built_is_used_as_it_is() {
        let dir = crate::TempDir::new("prebuilt-bin");

        dir.write("jaic", "");
        let found = |declared, name| super::built_by_the_run(dir.path(), name, declared);

        assert_eq!(found(true, "jaic"), Some(dir.join("jaic")));
        assert_eq!(found(false, "jaic"), None);
        assert_eq!(found(true, "jailsp"), None);
    }

    use super::*;

    #[test]
    fn the_functions_of_a_pdb_are_listed_by_address() {
        let dump = "\
  Mod 0000 | `C:\\work\\a.exe.o`:
       4 | S_OBJNAME [size = 12] sig=0, ``
      64 | S_LPROC32 [size = 68] `second`
           parent = 0, end = 272, addr = 0001:0592, code size = 56
     164 | S_LOCAL [size = 20] `builder`
           type=0x1003 (String_Builder*), flags = param
     276 | S_GPROC32 [size = 60] `first#1.2`
           parent = 0, end = 368, addr = 0001:00ff, code size = 56
     400 | S_LPROC32 [size = 60] `other_segment`
           parent = 0, end = 368, addr = 0002:0000, code size = 56
";

        assert_eq!(
            pdb_function_names(dump),
            ["first#1.2", "second", "other_segment"]
        );
    }

    #[test]
    fn building_a_binary_that_is_current_leaves_it_as_it_was() {
        // A package of the test's own: building one of the workspace's programs here would replace
        // it under the tests that are running it.
        let dir = crate::tmp::TempDir::new("current-build");

        dir.write(
            "Cargo.toml",
            "[package]\nname = \"current\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n",
        );
        dir.write(
            "Cargo.lock",
            "version = 4\n\n[[package]]\nname = \"current\"\nversion = \"0.0.0\"\n",
        );
        dir.write("src/main.rs", "fn main() {}\n");

        let file = format!("current{}", std::env::consts::EXE_SUFFIX);
        let build = || {
            cargo_build(
                dir.path(),
                &dir.path().join("target"),
                "dev",
                "current",
                &[],
                &file,
            )
        };
        let path = build();
        let stamp = || std::fs::metadata(&path).unwrap().modified().unwrap();
        let before = stamp();

        std::thread::sleep(std::time::Duration::from_millis(1100));
        build();

        assert_eq!(stamp(), before);
    }

    #[test]
    fn the_profile_folder_is_found_from_a_test_beside_its_dependencies_or_in_a_build_output() {
        let profile = Path::new("/work/target/debug");

        assert_eq!(
            profile_dir_of(&profile.join("deps").join("integration-1")),
            Some(profile.to_path_buf())
        );
        assert_eq!(
            profile_dir_of(&profile.join("build/jacket/hash/out/integration-1")),
            Some(profile.to_path_buf())
        );
        assert_eq!(profile_dir_of(Path::new("/elsewhere/x")), None);
    }

    #[test]
    fn a_build_for_a_triple_goes_where_the_run_built() {
        let triple = || Some("x86_64-pc-windows-msvc".to_string());
        let target =
            |profile: &str, build_target| super::target_directory(Path::new(profile), build_target);

        assert_eq!(
            target("/t/x86_64-pc-windows-msvc/debug", triple()),
            Path::new("/t")
        );
        assert_eq!(target("/t/debug", triple()), Path::new("/t"));
        assert_eq!(target("/t/debug", None), Path::new("/t"));
    }

    #[test]
    fn a_built_file_is_taken_from_what_cargo_reports() {
        // With `CARGO_BUILD_TARGET` set, the build lands a folder per triple deeper than its
        // target directory suggests.
        let messages = concat!(
            r#"{"reason":"compiler-artifact","filenames":["/t/x/debug/deps/libother.rlib"]}"#,
            "\n",
            r#"{"reason":"compiler-artifact","filenames":["/t/x/debug/jaic_backend.dll.lib","/t/x/debug/jaic_backend.dll"]}"#,
            "\n",
            r#"{"reason":"build-finished","success":true}"#,
        );

        assert_eq!(
            artifact_named(messages, "jaic_backend.dll"),
            Some(PathBuf::from("/t/x/debug/jaic_backend.dll"))
        );
        assert_eq!(artifact_named(messages, "jaic"), None);
    }

    #[test]
    fn a_path_is_used_as_given() {
        let dir = crate::tmp::TempDir::new("toolchain-direct");
        let file = dir.write("tool", "");

        assert_eq!(find(file.to_str().unwrap()), Some(file));
    }

    #[cfg(unix)]
    #[test]
    fn a_node_older_than_24_is_skipped_with_a_note() {
        let dir = crate::tmp::TempDir::new("toolchain-old-node");
        let node = dir.join("node");

        crate::program::write(&node, "#!/bin/sh\necho v22.23.1\n");
        assert!(!node_is_new_enough(&node, false));
        assert!(std::panic::catch_unwind(|| node_is_new_enough(&node, true)).is_err());
    }

    #[test]
    fn node_versions_parse() {
        assert_eq!(parse_node_major("v24.12.0\n"), Some(24));
        assert_eq!(parse_node_major("20.1.0"), Some(20));
        assert_eq!(parse_node_major("nonsense"), None);
    }

    #[test]
    fn an_absent_optional_tool_is_skipped() {
        assert_eq!(optional("definitely-not-a-real-tool-name"), None);
    }

    #[test]
    fn a_target_is_buildable_when_the_host_can_link_it() {
        // The host's own target always links where the tests run.
        assert!(buildable(&jaic::target::Target::host().to_string()));
    }
}

#[cfg(test)]
mod unavailable_tests {
    use super::{database_url_or_note, settle};

    #[test]
    #[should_panic(expected = "JACKET_DATABASE_URL")]
    fn a_missing_database_url_fails_where_the_database_is_required() {
        let _ = database_url_or_note(None, true);
    }

    #[test]
    #[should_panic(expected = "JACKET_DATABASE_URL")]
    fn an_empty_database_url_counts_as_missing() {
        let _ = database_url_or_note(Some(String::new()), true);
    }

    #[test]
    fn a_missing_database_url_skips_elsewhere_and_a_set_one_is_used() {
        assert_eq!(database_url_or_note(None, false), None);
        assert_eq!(
            database_url_or_note(Some("postgres://x".into()), true),
            Some("postgres://x".into())
        );
    }

    #[test]
    #[should_panic(expected = "build `jaic` first")]
    fn a_strict_host_fails_with_the_hint() {
        settle(true, "`jaic` is not built", "build `jaic` first");
    }

    #[test]
    #[should_panic(expected = "`jaic` is not built")]
    fn a_strict_host_names_what_is_missing() {
        settle(true, "`jaic` is not built", "build `jaic` first");
    }

    #[test]
    fn a_lenient_host_skips() {
        settle(false, "`jaic` is not built", "build `jaic` first");
    }
}
