//! The formatter build, Windows runtime programs and PDBs.
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::{TempDir, toolchain};

use super::{build_and_run, build_and_run_with, exe_path, formatter_fixtures, jaic, repo_root};

/// Whether a Windows crash runtime library is anywhere jaic looks for one: beside its source, in
/// the compiler's cache of built runtimes, or in a `native-libs` folder under the build output.
fn windows_crash_runtime_exists() -> bool {
    const NAMES: [&str; 6] = [
        "platform_io_windows_crash.lib",
        "platform_io_windows_crash.a",
        "libplatform_io_windows_crash.a",
        "platform_io_windows_crash.dll.a",
        "libplatform_io_windows_crash.dll.a",
        "platform_io_windows_crash.dll",
    ];

    let holds = |dir: &Path| NAMES.iter().any(|name| dir.join(name).is_file());
    let subfolders = |dir: PathBuf| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .collect()
    };
    let target = jacket_config::env::OUTPUT_DIR
        .os()
        .map_or_else(|| repo_root().join("target"), PathBuf::from);
    let mut places = vec![repo_root().join("stdlib/internal/runtime/crash-native")];

    places.extend(subfolders(target.join("native-libs")));

    if let Ok(cache) = jacket_config::user_cache_dir() {
        places.extend(subfolders(cache.join("jaic/crash-runtime")));
    }

    places.iter().any(|dir| holds(dir))
}

/// `jaifmt --stdin` says why it refuses input, on standard error.
fn refuses_with_a_reason(exe: &Path) {
    let mut child = Command::new(exe)
        .arg("--stdin")
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();

    std::io::Write::write_all(&mut child.stdin.take().unwrap(), b"f :: () {").unwrap();
    let refused = child.wait_with_output().unwrap();
    let why = String::from_utf8_lossy(&refused.stderr);

    assert_eq!(refused.status.code(), Some(2), "{why}");
    assert!(why.contains("<stdin>:1:"), "{why}");
}

/// `jaifmt --stdin --check` writes nothing and exits 1 for unformatted input.
fn checks_standard_input(exe: &Path) {
    for (input, code) in [("x :: 1;\n", 0), ("x   ::   1;\n", 1)] {
        let mut child = Command::new(exe)
            .args(["--stdin", "--check"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();

        std::io::Write::write_all(&mut child.stdin.take().unwrap(), input.as_bytes()).unwrap();
        let checked = child.wait_with_output().unwrap();

        assert_eq!(checked.status.code(), Some(code), "{input:?}");
        assert!(checked.stdout.is_empty(), "{input:?}");
    }
}

/// `jaifmt/` builds natively and behaves as documented: `--stdin` formats to stdout,
/// `--check` lists files that would change (exit 1) without writing, a plain run rewrites them,
/// ignore globs from the nearest jacket.toml apply, and malformed files are refused (exit 2).
#[test]
fn jaifmt_builds_and_formats() {
    // jaifmt walks directories through the POSIX module, which has no Windows side.
    if cfg!(windows) {
        return;
    }

    let dir = TempDir::new("native-jaifmt");

    std::fs::create_dir_all(dir.join("src/skipped")).unwrap();
    let exe = exe_path(&dir, "jaifmt");
    let build = jaic!()
        .arg(repo_root().join("jaifmt/main.jai"))
        .args(["-O2", "-exe"])
        .arg(&exe)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );

    // Built for baseline x86-64, not this machine's CPU: release archives are built on one CI
    // runner and run on others (the 0.4.1 jaifmt used AVX-512 and died with SIGILL elsewhere).
    // The one wide code the stdlib carries is the `*_wide` byte searches, each compiled for AVX2
    // and reached only through a table that picks it when the CPU has AVX2 (Extensions/Byte_Search).
    if cfg!(all(target_os = "linux", target_arch = "x86_64"))
        && let Ok(dump) = Command::new("objdump").arg("-d").arg(&exe).output()
    {
        let dump = String::from_utf8_lossy(&dump.stdout);
        let mut symbol = "";
        let mut beyond = None;

        for line in dump.lines() {
            if line.ends_with(">:") {
                symbol = line;
            } else if !symbol.contains("_wide")
                && (line.contains("%ymm") || line.contains("%zmm") || line.contains("{%k"))
            {
                beyond = Some((symbol, line));
                break;
            }
        }

        assert!(beyond.is_none(), "beyond baseline x86-64: {beyond:?}");
    }

    let format_stdin = |input: &[u8]| {
        let mut child = Command::new(&exe)
            .arg("--stdin")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();

        use std::io::Write;
        // Writes everything, then closes the pipe (as Homebrew's `pipe_output` does).
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();

        assert!(
            output.status.success(),
            "{:?}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    };

    assert_eq!(
        format_stdin(b"f :: ()\n{\n  x:=1;\n}\n"),
        "f :: () {\n    x := 1;\n}\n"
    );
    // Input that ends without a newline.
    assert_eq!(
        format_stdin(b"main::(){x:=1;}"),
        "main :: () {\n    x := 1;\n}\n"
    );
    assert_eq!(format_stdin(b""), "");

    refuses_with_a_reason(&exe);
    checks_standard_input(&exe);

    let messy = "main :: () {\nx:=1;\n}\n";
    let bad_source = "f :: () { x := (1; }\n";

    std::fs::write(
        dir.join("jacket.toml"),
        "[format]\nindent-width = 2\nignore = [\"src/skipped\"]\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/a.jai"), messy).unwrap();
    std::fs::write(dir.join("src/skipped/b.jai"), messy).unwrap();
    std::fs::write(dir.join("src/bad.jai"), bad_source).unwrap();
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let fmt = |args: &[&str]| {
        Command::new(&exe)
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap()
    };

    // `--is-ignored` answers the ignore list: 0 ignored, 1 formatted, 2 for a config error.
    assert_eq!(
        fmt(&["--is-ignored", "src/skipped/b.jai"]).status.code(),
        Some(0)
    );
    assert_eq!(fmt(&["--is-ignored", "src/a.jai"]).status.code(), Some(1));
    assert_eq!(
        fmt(&["--is-ignored", "src/a.jai", "--check"]).status.code(),
        Some(2)
    );

    let check = fmt(&["--check", "src/a.jai"]);

    assert_eq!(check.status.code(), Some(1));
    // Paths below the current directory are shown relative to it.
    assert_eq!(String::from_utf8_lossy(&check.stdout), "src/a.jai:2\n");
    // The hint goes to stderr, so the list stays machine-readable.
    assert!(
        String::from_utf8_lossy(&check.stderr)
            .contains("https://jacket.matteopolak.com/format-rules")
    );
    assert_eq!(read("src/a.jai"), messy);

    let rewrite = fmt(&["src"]);

    assert_eq!(rewrite.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&rewrite.stderr);

    assert!(
        stderr
            .contains("src/bad.jai:1:20: error: unbalanced `}`\nhelp: the file was left unchanged"),
        "{stderr}"
    );
    // Command-line mistakes say what is wrong and what to do instead.
    let missing = fmt(&["src/nope.jai"]);

    assert_eq!(missing.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&missing.stderr),
        "error: `src/nope.jai` does not exist\nhelp: relative paths start from the current directory\n"
    );
    let unknown = fmt(&["--chek", "src"]);

    assert_eq!(unknown.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&unknown.stderr),
        "error: unknown option `--chek`\nhelp: did you mean `--check`?\nusage: jaifmt [OPTIONS] [PATHS]...\nFor more information, run `jaifmt --help`.\n"
    );
    // --help is generated from the option declarations and goes to stdout (exit 0).
    let help = fmt(&["--help"]);

    assert_eq!(help.status.code(), Some(0));
    let help = String::from_utf8_lossy(&help.stdout);

    assert!(
        help.contains("Usage: jaifmt [OPTIONS] [PATHS]..."),
        "{help}"
    );
    assert!(help.contains("--config <FILE>"), "{help}");
    // --stdin and paths exclude each other.
    let both = fmt(&["--stdin", "src"]);

    assert_eq!(both.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&both.stderr)
            .starts_with("error: `<PATHS>` cannot be used with `--stdin`\n")
    );
    assert_eq!(read("src/a.jai"), "main :: () {\n  x := 1;\n}\n");
    assert_eq!(read("src/skipped/b.jai"), messy);
    assert_eq!(read("src/bad.jai"), bad_source);

    std::fs::remove_file(dir.join("src/bad.jai")).unwrap();
    assert_eq!(fmt(&["--check", "src"]).status.code(), Some(0));

    // With no path, the directory of the nearest jacket.toml is formatted, from any folder in
    // it, and its ignore list applies.
    std::fs::write(dir.join("src/c.jai"), messy).unwrap();
    let from_inside = Command::new(&exe)
        .arg("--check")
        .current_dir(dir.join("src/skipped"))
        .output()
        .unwrap();

    assert_eq!(from_inside.status.code(), Some(1));
    // Only `c.jai` is listed: `skipped/b.jai` is ignored. A path outside the working folder is
    // shown in full.
    let listed = String::from_utf8_lossy(&from_inside.stdout);

    assert!(listed.ends_with("/src/c.jai:2\n"), "{listed}");
    assert_eq!(listed.lines().count(), 1, "{listed}");
    assert_eq!(fmt(&[]).status.code(), Some(0));
    assert_eq!(read("src/c.jai"), "main :: () {\n  x := 1;\n}\n");
    assert_eq!(read("src/skipped/b.jai"), messy);
}

/// `jaic jaifmt/build.jai - -o <file>` builds the same jaifmt through the Compiler module,
/// and an unknown metaprogram argument fails the build.
#[test]
fn jaifmt_build_metaprogram() {
    if cfg!(windows) {
        return;
    }

    let dir = TempDir::new("native-jaifmt-metaprogram");
    let exe = exe_path(&dir, "jaifmt");
    let build = jaic!()
        .arg(repo_root().join("jaifmt/build.jai"))
        .args(["-", "-o"])
        .arg(&exe)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut child = Command::new(&exe)
        .arg("--stdin")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();

    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"f :: ()\n{\n  x:=1;\n}\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "f :: () {\n    x := 1;\n}\n"
    );

    let bad = jaic!()
        .arg(repo_root().join("jaifmt/build.jai"))
        .args(["-", "bogus"])
        .output()
        .unwrap();

    assert!(!bad.status.success());
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("invalid value `bogus` for `<TARGET>`"),
        "{}",
        String::from_utf8_lossy(&bad.stderr)
    );
}

/// jaifmt formats every Jai file in a copy of the repository's stdlib, tests and tools (each one
/// passes its token-equivalence check), and formatting the result again changes nothing.
#[test]
fn jaifmt_is_idempotent_on_the_repository() {
    if cfg!(windows) {
        return;
    }

    let dir = TempDir::new("native-jaifmt-idempotence");
    let exe = exe_path(&dir, "jaifmt");
    let build = jaic!()
        .arg(repo_root().join("jaifmt/main.jai"))
        .args(["-O2", "-exe"])
        .arg(&exe)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );

    fn copy_jai(from: &Path, to: &Path, count: &mut usize) {
        for entry in std::fs::read_dir(from).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap();

            if path.is_dir() {
                // tests/corpus holds deliberately malformed and byte-pinned fixtures, and
                // tests/spec/negative holds programs whose brackets are unbalanced on purpose.
                let malformed =
                    name == "corpus" || (name == "negative" && from.ends_with("tests/spec"));
                // jacket's output folder (`jacket test` or `jacket build` leaves one in a
                // workspace) holds generated files, not sources.
                let output = path.join("CACHEDIR.TAG").exists();

                if !malformed && !output {
                    copy_jai(&path, &to.join(name), count);
                }
            } else if path.extension().is_some_and(|e| e == "jai")
                && !formatter_fixtures::is_appledouble_metadata(&path)
            {
                std::fs::create_dir_all(to).unwrap();
                let destination = to.join(name);

                std::fs::copy(&path, &destination).unwrap();
                // Frozen source inputs may be read-only. This test formats its
                // own copy; the original file's protections stay untouched.
                let mut permissions = std::fs::metadata(&destination).unwrap().permissions();

                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    permissions.set_mode(permissions.mode() | 0o200);
                }
                #[cfg(not(unix))]
                #[expect(
                    clippy::permissions_set_readonly_false,
                    reason = "off Unix, read-only is the only permission bit there is"
                )]
                permissions.set_readonly(false);
                std::fs::set_permissions(&destination, permissions).unwrap();
                *count += 1;
            }
        }
    }

    let tree = dir.join("tree");
    let mut count = 0;
    let protected = dir.join("protected-input");

    std::fs::create_dir_all(&protected).unwrap();
    let protected_file = protected.join("read-only.jai");
    let protected_text = "main :: () { value:=1; }\n";

    std::fs::write(&protected_file, protected_text).unwrap();
    let mut protected_permissions = std::fs::metadata(&protected_file).unwrap().permissions();

    protected_permissions.set_readonly(true);
    std::fs::set_permissions(&protected_file, protected_permissions).unwrap();
    let readonly_retained = std::fs::metadata(&protected_file)
        .unwrap()
        .permissions()
        .readonly();

    // Some transport filesystems accept chmod but discard write-bit changes.
    // CI must exercise the actual readonly premise on a capable filesystem.
    formatter_fixtures::require_readonly_capability(
        readonly_retained,
        jacket_config::env::TEST_REQUIRE_TOOLS.is_set(),
    );

    if !readonly_retained {
        eprintln!(
            "readonly capability unavailable: set_permissions succeeded but {} remains writable; copy formatting and idempotence checks still run",
            protected_file.display()
        );
    }

    copy_jai(&protected, &tree.join("protected-input"), &mut count);

    for part in [
        "stdlib",
        "tests",
        "tools",
        "jaifmt",
        "benchmarks",
        "examples",
    ] {
        let source = repo_root().join(part);

        if source.is_dir() {
            copy_jai(&source, &tree.join(part), &mut count);
        }
    }

    assert!(count > 300, "only {count} Jai files copied");
    let run = |args: &[&str]| Command::new(&exe).args(args).arg(&tree).output().unwrap();
    let first = run(&[]);

    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let again = run(&["--check"]);

    assert_eq!(
        again.status.code(),
        Some(0),
        "not idempotent:\n{}",
        String::from_utf8_lossy(&again.stdout)
    );
    assert_eq!(
        std::fs::read_to_string(&protected_file).unwrap(),
        protected_text
    );
    assert_eq!(
        std::fs::metadata(protected_file)
            .unwrap()
            .permissions()
            .readonly(),
        readonly_retained,
        "formatting a copy must preserve the original permissions"
    );
}

/// The Windows runtime test program: natively wherever the tests run, and cross-built with
/// `-os windows` (x64, and `-cpu arm64`) when a MinGW-w64 toolchain for that CPU is installed
/// (the result is checked to be a PE executable for it; CI runs them on Windows, see
/// `tools/native_libs/windows_cross.py`).
#[allow(
    clippy::disallowed_methods,
    reason = "reads fields of a PE file, which is little-endian"
)]
#[test]
fn windows_runtime_program() {
    let dir = TempDir::new("native-windows-runtime");
    let source = repo_root().join("tests/compiler/native/windows/runtime.jai");
    let output = build_and_run(&source, &dir, "runtime").unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "ok\n",
        "{}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    if cfg!(windows) {
        // Its threads run on the interpreter's scheduler through the Win32 calls, and its
        // arguments come back through GetCommandLineW as the program's, not jaic's.
        let run = jaic!()
            .arg("-interp")
            .arg(&source)
            .args(["--", "runtime-arg"])
            .output()
            .unwrap();

        assert_eq!(
            String::from_utf8_lossy(&run.stdout).replace('\r', ""),
            "ok\n",
            "jaic -interp: {}: {}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        );

        return;
    }

    // x64 with MinGW-w64 GCC (or llvm-mingw), arm64 with llvm-mingw; each only when installed.
    // The machine field: IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64.
    for (cpu, toolchain, machine) in [
        ("x64", "x86_64-w64-mingw32-gcc", 0x8664),
        ("arm64", "aarch64-w64-mingw32-clang", 0xaa64),
    ] {
        if Command::new(toolchain).arg("--version").output().is_err() {
            continue;
        }

        if !windows_crash_runtime_exists() {
            eprintln!(
                "skipping {cpu}: the Windows crash runtime (platform_io_windows_crash) is not built here; `tools/native_libs/windows_cross.py` builds it"
            );
            continue;
        }

        let name = format!("cross-{cpu}");
        let build = jaic!()
            .arg(&source)
            .args(["-os", "windows", "-cpu", cpu, "-exe"])
            .arg(dir.join(&name))
            .output()
            .unwrap();

        assert!(
            build.status.success(),
            "{cpu}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let image = std::fs::read(dir.join(format!("{name}.exe"))).unwrap();

        assert_eq!(&image[..2], b"MZ");
        let pe = u32::from_le_bytes(image[0x3c..0x40].try_into().unwrap()) as usize;

        // No time of the link, so that two builds of one program are the same bytes.
        assert_eq!(image[pe + 8..pe + 12], [0; 4], "{cpu}: the time stamp");

        assert_eq!(&image[pe..pe + 4], b"PE\0\0");
        assert_eq!(
            u16::from_le_bytes([image[pe + 4], image[pe + 5]]),
            machine,
            "{cpu}"
        );
    }
}

/// The stdlib's thread tests under `jaic -interp`: on Windows they exercise the Win32 side of the
/// interpreter's thread scheduler (`CreateThread`, critical sections, condition variables,
/// `WaitForSingleObject`, `Sleep`); elsewhere the pthread side, as the sweep does.
#[test]
fn interpreted_threads() {
    let dir = repo_root().join("tests/compiler/regressions");
    let mut checked = 0;

    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();

        if !(name.starts_with("threads-") && name.ends_with(".jai")) {
            continue;
        }

        let run = jaic!()
            .arg("-interp")
            .arg(&path)
            .current_dir(&dir)
            .output()
            .unwrap();

        assert_eq!(
            String::from_utf8_lossy(&run.stdout).replace('\r', ""),
            "ok\n",
            "{name}: {}: {}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        );
        checked += 1;
    }

    assert!(
        checked >= 2,
        "no tests/compiler/regressions/threads-*.jai found"
    );
}

/// MSVC builds keep their `CodeView` in a PDB next to the executable (`/DEBUG /PDB:`), with line
/// information for the Jai source, and write none with `-no_debug_info`. The line check needs
/// `llvm-pdbutil` (part of the LLVM release CI installs; required when `CI` is set).
#[test]
fn msvc_builds_write_a_pdb() {
    pdb_is_written(&[], "native-pdb");
}

/// The same for the `direct` code generator's `CodeView`.
#[test]
fn direct_msvc_builds_write_a_pdb() {
    pdb_is_written(&["-backend", "direct"], "native-pdb-direct");
}

fn pdb_is_written(args: &[&str], name: &str) {
    if !cfg!(all(windows, target_env = "msvc")) {
        return;
    }

    let dir = TempDir::new(name);
    let source = dir.join("pdb_lines.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         twice :: (x: int) -> int {\n\
             return x * 2;\n\
         }\n\
         main :: () {\n\
             print(\"%\\n\", twice(21));\n\
         }\n",
    )
    .unwrap();
    let pdb = dir.join("pdb_lines.pdb");
    let _ = std::fs::remove_file(&pdb);
    let output = build_and_run_with(&source, &dir, "pdb_lines", args).unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout).replace('\r', ""),
        "42\n"
    );
    assert!(pdb.is_file(), "no {} after jaic", pdb.display());

    match toolchain::command("llvm-pdbutil")
        .args(["dump", "-l"])
        .arg(&pdb)
        .output()
    {
        Ok(dump) => {
            let text = String::from_utf8_lossy(&dump.stdout);

            assert!(
                dump.status.success(),
                "{}",
                String::from_utf8_lossy(&dump.stderr)
            );
            // The line table of the module names the source and the line of `return x * 2`.
            assert!(
                text.contains("pdb_lines.jai"),
                "no source file in the PDB:\n{text}"
            );
            assert!(
                text.lines().any(|l| l
                    .split_whitespace()
                    .any(|w| w.starts_with("3:") || w == "3")),
                "no line 3 in the PDB:\n{text}"
            );
        }
        // CI installs the LLVM release, which has it, and sets the variable.
        Err(e) if jacket_config::env::TEST_REQUIRE_TOOLS.is_set() => panic!("llvm-pdbutil: {e}"),
        Err(_) => eprintln!("llvm-pdbutil not found: skipping the line information check"),
    }

    let _ = std::fs::remove_file(&pdb);
    let build = jaic!()
        .args(args)
        .arg(&source)
        .arg("-no_debug_info")
        .arg("-exe")
        .arg(exe_path(&dir, "pdb_lines"))
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(!pdb.exists(), "-no_debug_info still wrote a PDB");
}

/// An MSVC executable that exports a procedure links without the import library and export file
/// the linker would write for it: the output folder holds the program and its PDB.
#[test]
fn an_executable_with_a_program_export_leaves_no_import_library() {
    if !cfg!(all(windows, target_env = "msvc")) {
        return;
    }

    let dir = TempDir::new("native-exe-exports");
    let source = dir.join("with_export.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n\
         #program_export\n\
         exported :: () -> s32 #no_context { return 42; }\n\
         main :: () { print(\"%\\n\", exported()); }\n",
    )
    .unwrap();
    let output = build_and_run_with(&source, &dir, "with_export", &[]).unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout).replace('\r', ""),
        "42\n"
    );

    for extension in ["lib", "exp"] {
        let left = dir.join(format!("with_export.{extension}"));

        assert!(!left.exists(), "the linker left {}", left.display());
    }
}

/// A static system library that no DLL stands behind (`Uuid.lib`, which holds the GUIDs of the
/// Windows interfaces) gives the interpreter the data it defines; a symbol it does not define is
/// reported by name.
#[test]
fn the_interpreter_reads_data_from_a_static_system_library() {
    if !cfg!(all(windows, target_env = "msvc")) {
        return;
    }

    let dir = TempDir::new("native-static-data");
    let header = "#import \"Basic\";\n\
         GUID :: struct { a: u32; b: u16; c: u16; d: [8] u8; }\n\
         uuid :: #library,system \"uuid\";\n";

    std::fs::write(
        dir.join("guid.jai"),
        format!(
            "{header}IID_IUnknown: GUID #elsewhere uuid;\n\
             main :: () {{ print(\"% %\\n\", IID_IUnknown.d[0], IID_IUnknown.d[7]); }}\n"
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("absent.jai"),
        format!(
            "{header}No_Such_Guid_In_Uuid: GUID #elsewhere uuid;\n\
             main :: () {{ print(\"%\\n\", No_Such_Guid_In_Uuid.a); }}\n"
        ),
    )
    .unwrap();

    let run = |file: &str| {
        jaic!()
            .args([file, "-interp"])
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    let found = run("guid.jai");

    assert!(
        found.status.success(),
        "{}",
        String::from_utf8_lossy(&found.stderr)
    );
    // The GUID of IUnknown is 00000000-0000-0000-C000-000000000046.
    assert_eq!(
        String::from_utf8_lossy(&found.stdout).replace('\r', ""),
        "192 70\n"
    );

    let absent = run("absent.jai");
    let text = String::from_utf8_lossy(&absent.stderr);

    assert!(!absent.status.success());
    assert!(text.contains("No_Such_Guid_In_Uuid"), "{text}");
}

/// Data a static system library defines (`Uuid.lib`'s GUIDs) is referenced by its own name, not
/// through `__imp_` as a DLL's variables are, so a native build links and reads it, with each
/// code generator.
#[test]
fn a_native_build_reads_data_from_a_static_system_library() {
    if !cfg!(all(windows, target_env = "msvc")) {
        return;
    }

    for backend in ["direct", "cranelift", "llvm"] {
        let dir = TempDir::new(&format!("native-static-data-{backend}"));
        let source = dir.join("static_guid.jai");

        std::fs::write(
            &source,
            "#import \"Basic\";\n\
             GUID :: struct { a: u32; b: u16; c: u16; d: [8] u8; }\n\
             uuid :: #library,system \"uuid\";\n\
             IID_IUnknown: GUID #elsewhere uuid;\n\
             main :: () { print(\"% % % %\\n\", IID_IUnknown.a, IID_IUnknown.d[0], IID_IUnknown.d[7], size_of(GUID)); }\n",
        )
        .unwrap();
        let output = build_and_run_with(&source, &dir, "static_guid", &["-backend", backend])
            .unwrap_or_else(|e| panic!("{backend}: {e}"));

        // 00000000-0000-0000-C000-000000000046
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).replace('\r', ""),
            "0 192 70 16\n",
            "{backend}"
        );
    }
}
