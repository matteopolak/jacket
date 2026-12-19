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
//! - [`require`]: a tool every CI host has. Missing on CI (`CI` is set), the test fails;
//!   elsewhere it is skipped.
//! - [`optional`]: a tool only some hosts have (MinGW, `node`, `lld-link`). Always skipped.
//!
//! [`buildable`] asks the same question of a whole target: can `jaic` link for it here, with the
//! linker, sysroot and builtins its lookup finds? The answer and the install notes come from
//! `jaic-toolchain`, the code the compiler itself runs.

use std::path::{Path, PathBuf};
use std::process::Command;

use jaic_toolchain::builtins::find_builtins;
use jaic_toolchain::linker::find_linker;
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

    if let Some(reason) = host_cannot_build(target) {
        skip(&format!("cannot build for {triple}: {reason}"));
        return false;
    }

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

/// Why `jaic` on this host can never build for `target`, whatever tools are installed: a limit
/// of the host, not a missing tool, so a [`strict`] run skips too.
///
/// The Windows `jaic` links an LLVM without the AVR backend (docs/targets/embedded.md).
fn host_cannot_build(target: jaic::target::Target) -> Option<&'static str> {
    (cfg!(windows) && target.cpu == jaic::target::TargetCpu::Avr)
        .then_some("the LLVM the Windows jaic links has no AVR backend")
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

        assert!(
            !strict(),
            "required test tool `{name}` from the pinned LLVM is not installed\nnote: {note}"
        );
        skip(&format!(
            "`{name}` from the pinned LLVM is not installed\nnote: {note}"
        ));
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

        assert!(
            !must_exist,
            "required test tool `{name}` is not installed\nnote: {note}"
        );
        skip(&format!("`{name}` is not installed\nnote: {note}"));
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

/// The `jaifmt` of this checkout, `<target directory>/jaifmt`, built the way `dev.py` builds it:
/// `python3 tools/dev/dev.py ensure-jaifmt` rebuilds it when `jaic` or its sources are newer or
/// it came from another checkout (once per test process). Never one from `PATH`.
///
/// # Panics
///
/// When the build fails or the file is missing afterwards, naming the command.
#[must_use]
pub fn built_jaifmt() -> PathBuf {
    static BUILT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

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
                "CARGO_TARGET_DIR={} PYTHONPATH=tools {python} tools/dev/dev.py ensure-jaifmt",
                target.display()
            );
            // The tests run in separate processes: one builds while the others wait.
            let lock = std::fs::File::create(target.join("jaifmt.lock"))
                .unwrap_or_else(|e| panic!("cannot make the lock for `{command}`: {e}"));

            lock.lock().expect("lock jaifmt.lock");
            let status = Command::new(python)
                .args(["tools/dev/dev.py", "ensure-jaifmt"])
                .current_dir(&root)
                .env("CARGO_TARGET_DIR", &target)
                .env("PYTHONPATH", root.join("tools"))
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
/// the running test and returns its path. Test processes that run at once take turns on a lock
/// file in the target directory, and the build leaves a binary that is up to date as it was.
fn build_workspace_bin(package: &str, bin: &str) -> PathBuf {
    let profile_dir = profile_dir();
    let target = profile_dir
        .parent()
        .expect("the profile folder is in the target directory");
    let folder = profile_dir
        .file_name()
        .and_then(|name| name.to_str())
        .expect("profile name");
    let profile = if folder == "debug" {
        "dev"
    } else {
        folder
    };
    let command = format!(
        "cargo build --locked -p {package} --bin {bin} --profile {profile} --target-dir {}",
        target.display()
    );
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(target.join(".workspace-bin.lock"))
        .unwrap_or_else(|e| panic!("cannot open the build lock in {}: {e}", target.display()));

    lock.lock()
        .unwrap_or_else(|e| panic!("cannot take the build lock in {}: {e}", target.display()));

    let status = Command::new("cargo")
        .args([
            "build",
            "--quiet",
            "--locked",
            "-p",
            package,
            "--bin",
            bin,
            "--profile",
            profile,
        ])
        .arg("--target-dir")
        .arg(target)
        .status()
        .unwrap_or_else(|e| panic!("cannot run `{command}`: {e}"));

    assert!(status.success(), "`{command}` failed");
    let path = profile_dir.join(format!("{bin}{}", std::env::consts::EXE_SUFFIX));

    assert!(
        path.is_file(),
        "`{command}` did not make {}",
        path.display()
    );
    path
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
    use super::*;

    #[test]
    fn building_a_binary_that_is_current_leaves_it_as_it_was() {
        let path = build_workspace_bin("jaic-cli", "jaic");
        let stamp = || std::fs::metadata(&path).unwrap().modified().unwrap();
        let before = stamp();

        std::thread::sleep(std::time::Duration::from_millis(1100));
        build_workspace_bin("jaic-cli", "jaic");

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
    fn a_path_is_used_as_given() {
        let dir = crate::tmp::TempDir::new("toolchain-direct");
        let file = dir.write("tool", "");

        assert_eq!(find(file.to_str().unwrap()), Some(file));
    }

    #[test]
    fn a_node_older_than_24_is_skipped_with_a_note() {
        let dir = crate::tmp::TempDir::new("toolchain-old-node");
        let node = dir.write("node", "#!/bin/sh\necho v22.23.1\n");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(!node_is_new_enough(&node, false));
            assert!(std::panic::catch_unwind(|| node_is_new_enough(&node, true)).is_err());
        }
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

    #[test]
    fn only_the_windows_jaic_lacks_the_avr_backend() {
        let avr = jaic::target::Target::parse("avr-none-elf").unwrap();

        assert_eq!(host_cannot_build(avr).is_some(), cfg!(windows));
        assert!(host_cannot_build(jaic::target::Target::host()).is_none());
    }
}
