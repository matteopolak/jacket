//! Native debug information (`docs/targets/debug-info.md`): the DWARF `jaic` emits
//! is valid and describes the program, and a debugger can use it. Tests skip when
//! `llvm-dwarfdump` or `lldb` is not installed.
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::TempDir;
use test_support::jaic;
use test_support::toolchain;

#[cfg(not(windows))]
#[path = "debug_info/results.rs"]
mod results;

/// Fails, naming the install command, when a tool the `direct` tests need is missing: those
/// tests are never skipped for lack of one.
#[cfg(not(windows))]
fn need_tools(tools: &[&str]) {
    for tool in tools {
        let found = match *tool {
            "llvm-dwarfdump" => jacket_config::llvm::tool(tool).map(|_| ()),
            _ => toolchain::command(tool)
                .arg("--version")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|_| ())
                .ok_or_else(|| {
                    format!("`{tool}` is needed\nnote: install it (Debian: `apt install gdb lldb`)")
                }),
        };

        if let Err(e) = found {
            panic!("{e}");
        }
    }
}

fn fixture() -> PathBuf {
    fixture_named("main.jai")
}

fn fixture_named(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/compiler/native/debug-info")
        .join(name)
}

/// Build the fixture into `dir/name` with extra arguments; returns the executable.
/// `collect` sets `JAIC_DSYM`, so a macOS build writes the `.dSYM` bundle even unoptimized
/// (by default an unoptimized build leaves the debugger to read DWARF from the objects).
fn build(
    dir: &str,
    name: &str,
    args: &[&str],
    units: Option<&str>,
    collect: bool,
) -> (TempDir, PathBuf) {
    let dir = TempDir::new(dir);
    let exe = build_in(&dir, name, args, units, collect);

    (dir, exe)
}

/// `build` into a directory the caller owns, so a test can build into it twice.
fn build_in(dir: &Path, name: &str, args: &[&str], units: Option<&str>, collect: bool) -> PathBuf {
    build_source(dir, &fixture(), name, args, units, collect)
}

fn build_source(
    dir: &Path,
    source: &Path,
    name: &str,
    args: &[&str],
    units: Option<&str>,
    collect: bool,
) -> PathBuf {
    let exe = dir.join(name);
    let _ = std::fs::remove_dir_all(dsym(&exe));
    let mut cmd = jaic!();

    cmd.arg(source)
        .arg("-exe")
        .arg(&exe)
        .args(args)
        .env("JAIC_PROGRESS", "plain")
        .current_dir(source.parent().unwrap());

    if let Some(units) = units {
        cmd.args(["-codegen_units", units]);
    }

    if collect {
        cmd.env("JAIC_DSYM", "1");
    }

    let out = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "build failed: {stderr}");

    // A Cranelift build that LLVM wrote instead would test LLVM's debug information.
    if args.windows(2).any(|a| a == ["-backend", "cranelift"]) {
        assert!(
            test_support::status::backend(&stderr).is_some_and(|b| b.starts_with("cranelift")),
            "Cranelift did not write the build:\n{stderr}"
        );
    }

    // The same for `direct`, which falls back to another backend for what it refuses.
    if args.windows(2).any(|a| a == ["-backend", "direct"]) {
        assert!(
            test_support::status::backend(&stderr).is_some_and(|b| b.starts_with("direct")),
            "direct did not write the build:\n{stderr}"
        );
    }

    exe
}

fn dsym(exe: &Path) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();

    name.push(".dSYM");
    PathBuf::from(name)
}

/// The actual DWARF payload, excluding filesystem metadata beside it in a bundle.
#[cfg(not(windows))]
fn debug_file(exe: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        dsym(exe)
            .join("Contents/Resources/DWARF")
            .join(exe.file_name().expect("executable filename"))
    } else {
        exe.to_path_buf()
    }
}

fn dwarfdump() -> Option<PathBuf> {
    test_support::toolchain::llvm_tool("llvm-dwarfdump")
        .ok()
        .filter(|tool| {
            Command::new(tool)
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
        })
}

fn run_dwarfdump(tool: &Path, args: &[&str], file: &Path) -> (bool, String) {
    let out = Command::new(tool).args(args).arg(file).output().unwrap();
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();

    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text)
}

/// `llvm-dwarfdump --verify`, minus its one false positive on ELF: GNU ld (and lld at
/// `-O2`) tail-merge the `SHF_MERGE|SHF_STRINGS` `.debug_str` section, so `count` can be
/// stored as the tail of `ensured_count`. That is valid DWARF (every offset still reads
/// the right NUL-terminated string, which the name checks below confirm), but the
/// verifier's `.debug_str_offsets` check expects each DWARF 5 string offset to follow a
/// NUL. gcc's own output never trips it: it refers to strings with `DW_FORM_strp`, which
/// that check does not cover. Any other diagnostic, including an offset past the end of
/// `.debug_str`, still fails.
#[cfg(not(windows))]
fn verify(tool: &Path, file: &Path) -> Result<(), String> {
    let (ok, text) = run_dwarfdump(tool, &["--verify"], file);

    if ok {
        return Ok(());
    }

    let tail_merged = |line: &str| {
        line.starts_with("error: .debug_str_offsets: contribution ")
            && line.ends_with("is neither zero nor immediately following a null character")
    };
    let summary = |line: &str| {
        line == "error: Aggregated error counts:"
            || (line.starts_with("error: Section contribution contains invalid string offset")
                && line.ends_with(" time(s)."))
    };
    let errors = || text.lines().filter(|l| l.starts_with("error:"));
    let tolerated = !cfg!(target_os = "macos")
        && errors().any(tail_merged)
        && errors().all(|l| tail_merged(l) || summary(l));

    if tolerated {
        Ok(())
    } else {
        Err(text)
    }
}

// Windows builds carry CodeView instead (`msvc_builds_write_a_pdb`, `jaic-cranelift`'s
// `tests/codeview.rs`).
#[cfg(not(windows))]
#[test]
fn dwarf_describes_procedures_variables_and_types() {
    dwarf_describes("debug-info-dwarf", "llvm");
}

/// The same for the Cranelift code generator's DWARF.
// Windows builds carry CodeView instead (`msvc_builds_write_a_pdb`, `jaic-cranelift`'s
// `tests/codeview.rs`).
#[cfg(not(windows))]
#[test]
#[cfg(feature = "llvm")]
fn cranelift_dwarf_describes_procedures_variables_and_types() {
    dwarf_describes("debug-info-dwarf-cranelift", "cranelift");
}

/// The same for the `direct` code generator's DWARF.
#[cfg(not(windows))]
#[test]
fn direct_dwarf_describes_procedures_variables_and_types() {
    need_tools(&["llvm-dwarfdump"]);
    dwarf_describes("debug-info-dwarf-direct", "direct");
}

#[cfg(not(windows))]
fn dwarf_describes(dir: &str, backend: &str) {
    let Some(tool) = dwarfdump() else {
        toolchain::unavailable(
            "`llvm-dwarfdump` is not installed",
            "install LLVM and point `LLVM_PREFIX` at it",
        );
        return;
    };
    let (_dir, exe) = build(dir, "prog", &["-backend", backend], None, true);
    let file = debug_file(&exe);

    if let Err(text) = verify(&tool, &file) {
        panic!("llvm-dwarfdump --verify failed:\n{text}");
    }

    describes(&tool, &file);
}

/// The fixture's procedures, files, variables, types and globals are in the DWARF of `file`.
#[cfg(not(windows))]
fn describes(tool: &Path, file: &Path) {
    let (_, info) = run_dwarfdump(tool, &["--debug-info", "--debug-line"], file);

    for expected in [
        // Procedures, with polymorph instances under their written name.
        "DW_AT_name\t(\"main\")",
        "DW_AT_name\t(\"scale\")",
        "DW_AT_name\t(\"total_of\")",
        // Both source files of a multi-file program.
        "main.jai",
        "shapes.jai",
        // Parameters and locals with Jai type names.
        "DW_TAG_formal_parameter",
        "DW_AT_name\t(\"inner\")",
        "DW_AT_name\t(\"it\")",
        "DW_AT_name\t(\"s64\")",
        "DW_AT_name\t(\"float32\")",
        "DW_AT_name\t(\"string\")",
        "DW_AT_name\t(\"[] s64\")",
        "DW_AT_name\t(\"[..] s64\")",
        "DW_AT_name\t(\"Vec2\")",
        "DW_TAG_enumeration_type",
        "DW_AT_name\t(\"GREEN\")",
        "DW_TAG_lexical_block",
        // Globals.
        "DW_AT_name\t(\"counter\")",
    ] {
        assert!(info.contains(expected), "missing {expected:?} in:\n{info}");
    }
}

/// The members of an anonymous union or struct, and those a `using Type;` adds, are members of
/// the type that holds them.
// Windows builds carry CodeView instead (`msvc_builds_write_a_pdb`, `jaic-cranelift`'s
// `tests/codeview.rs`).
#[cfg(not(windows))]
#[test]
fn dwarf_describes_the_members_of_anonymous_aggregates() {
    let Some(tool) = dwarfdump() else {
        toolchain::unavailable(
            "`llvm-dwarfdump` is not installed",
            "install LLVM and point `LLVM_PREFIX` at it",
        );
        return;
    };

    for backend in ["llvm", "direct"] {
        let dir = TempDir::new(&format!("debug-info-anonymous-{backend}"));
        let exe = build_source(
            &dir,
            &fixture_named("anonymous.jai"),
            "prog",
            &["-backend", backend],
            None,
            true,
        );
        let file = debug_file(&exe);

        if let Err(text) = verify(&tool, &file) {
            panic!("llvm-dwarfdump --verify failed ({backend}):\n{text}");
        }

        let (_, info) = run_dwarfdump(&tool, &["--debug-info"], &file);

        for member in [
            "header_id",
            "kind",
            "integer",
            "real",
            "low_half",
            "high_half",
            "second",
        ] {
            let expected = format!("DW_AT_name\t(\"{member}\")");

            assert!(
                info.contains(&expected),
                "{backend}: no member {member} in:\n{info}"
            );
        }
    }
}

/// Split codegen writes one compile unit per object; each must be complete on its own.
// Windows builds carry CodeView instead (`msvc_builds_write_a_pdb`, `jaic-cranelift`'s
// `tests/codeview.rs`).
#[cfg(not(windows))]
#[test]
fn dwarf_is_valid_with_split_codegen() {
    let Some(tool) = dwarfdump() else {
        toolchain::unavailable(
            "`llvm-dwarfdump` is not installed",
            "install LLVM and point `LLVM_PREFIX` at it",
        );
        return;
    };
    let (_dir, exe) = build(
        "debug-info-split",
        "prog",
        &["-backend", "llvm"],
        Some("3"),
        true,
    );
    let file = debug_file(&exe);

    if let Err(text) = verify(&tool, &file) {
        panic!("llvm-dwarfdump --verify failed:\n{text}");
    }

    let (_, info) = run_dwarfdump(&tool, &["--debug-info"], &file);

    assert_eq!(info.matches("DW_TAG_compile_unit").count(), 3, "{info}");
}

/// A program with many procedures gets several compile units from Cranelift, built side by side,
/// and the result is as valid and as complete as one unit.
// Windows builds carry CodeView instead (`msvc_builds_write_a_pdb`, `jaic-cranelift`'s
// `tests/codeview.rs`).
#[cfg(not(windows))]
#[test]
#[cfg(feature = "llvm")]
fn cranelift_dwarf_of_a_large_program_has_several_valid_units() {
    let Some(tool) = dwarfdump() else {
        toolchain::unavailable(
            "`llvm-dwarfdump` is not installed",
            "install LLVM and point `LLVM_PREFIX` at it",
        );
        return;
    };
    let dir = TempDir::new("debug-info-cranelift-units");
    let mut source = String::from("#import \"Basic\";\n");

    for i in 0..1500 {
        source.push_str(&format!(
            "step_{i} :: (x: s64) -> s64 {{ y := x + {i}; return y; }}\n"
        ));
    }

    source.push_str("main :: () { total := 0;\n");

    for i in 0..1500 {
        source.push_str(&format!("total += step_{i}(total);\n"));
    }

    source.push_str("print(\"%\\n\", total); }\n");
    std::fs::write(dir.join("main.jai"), source).unwrap();

    let exe = dir.join("prog");
    let out = jaic!()
        .arg(dir.join("main.jai"))
        .arg("-exe")
        .arg(&exe)
        .args(["-backend", "cranelift"])
        .env("JAIC_PROGRESS", "plain")
        .env("JAIC_DSYM", "1")
        .current_dir(&*dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "build failed: {stderr}");
    assert!(
        test_support::status::backend(&stderr).is_some_and(|b| b.starts_with("cranelift")),
        "{stderr}"
    );

    let file = debug_file(&exe);

    if let Err(text) = verify(&tool, &file) {
        panic!("llvm-dwarfdump --verify failed:\n{text}");
    }

    let (_, info) = run_dwarfdump(&tool, &["--debug-info"], &file);

    assert!(info.matches("DW_TAG_compile_unit").count() >= 2, "{info}");

    for name in ["step_0", "step_749", "step_1499", "main"] {
        assert!(
            info.contains(&format!("DW_AT_name\t(\"{name}\")")),
            "no {name}"
        );
    }

    let run = Command::new(&exe).output().unwrap();

    assert!(run.status.success());

    // A breakpoint in a procedure of the last unit and one of the first both resolve.
    if !lldb_available() {
        toolchain::unavailable(
            "`lldb` is not installed",
            "install it (Debian: `apt install lldb`)",
        );
        return;
    }

    let mut lldb = toolchain::command("lldb");
    let Some(out) = test_support::process::output_within(
        lldb.arg("--no-lldbinit")
            .arg("--batch")
            .args([
                "-o",
                "b step_1400",
                "-o",
                "b step_3",
                "-o",
                "run",
                "-o",
                "bt",
            ])
            .args(["-o", "continue", "-o", "bt"])
            .arg(&exe),
        LLDB_LIMIT,
    ) else {
        panic!("lldb did not finish the debug session in {LLDB_LIMIT:?}");
    };
    let text = String::from_utf8_lossy(&out.stdout);

    if text.contains("error: process launch failed") {
        toolchain::skip("lldb cannot launch processes here");
        return;
    }

    for expected in ["`step_3(x=", "`step_1400(x="] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }
}

/// Files with the same name in different folders each get a line table entry of their own, also
/// when one of them is the file of `main`: DWARF 5 on ELF folds a file named like the compile
/// unit's into entry 0, and the lines of every `module.jai` would read as the main file's.
// Windows builds carry CodeView instead (`msvc_builds_write_a_pdb`, `jaic-cranelift`'s
// `tests/codeview.rs`).
#[cfg(not(windows))]
#[test]
fn files_named_like_the_main_file_keep_their_own_line_table_entry() {
    let Some(tool) = dwarfdump() else {
        toolchain::unavailable(
            "`llvm-dwarfdump` is not installed",
            "install LLVM and point `LLVM_PREFIX` at it",
        );
        return;
    };
    let dir = TempDir::new("debug-info-same-name");

    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(
        dir.join("module.jai"),
        "#load \"lib/module.jai\";\nmain :: () { x := helper(2); if x != 4 { x = 0; } }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("lib/module.jai"),
        "helper :: (n: s64) -> s64 {\n    return n * 2;\n}\n",
    )
    .unwrap();
    let exe = dir.join("prog");
    let out = jaic!()
        .arg(dir.join("module.jai"))
        .arg("-exe")
        .arg(&exe)
        .env("JAIC_DSYM", "1")
        .current_dir(&*dir)
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (_, lines) = run_dwarfdump(&tool, &["--debug-line"], &debug_file(&exe));
    let in_lib = lines.lines().any(|l| {
        l.trim_start().starts_with("include_directories[") && l.trim_end().ends_with("/lib\"")
    });

    assert!(in_lib, "lib/module.jai has no entry in:\n{lines}");
}

/// The two wasm widths, as `jaic` flags.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const WASM: [&[&str]; 2] = [&["-target", "wasm32-wasi"], &["-os", "wasm"]];

/// Builds the fixture as a wasm module of `width` with `backend`, runs it under node 24, and
/// returns the module.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn wasm_module(dir: &TempDir, backend: &str, width: &[&str]) -> PathBuf {
    let mut args = vec!["-backend", backend];

    args.extend(width);

    let module = build_in(dir, &format!("prog-{}.wasm", width[1]), &args, None, false);
    let mut run = toolchain::node().expect("node 24 or newer is needed for wasm runs");
    let out = run
        .arg(test_support::repo::root().join("tools/wasi_run.ts"))
        .arg(&module)
        .current_dir(fixture().parent().unwrap())
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "{backend} {width:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    module
}

/// LLVM's wasm modules describe the fixture as its native builds do. `--verify` is not asked:
/// after `wasm-ld`, LLVM's `.debug_str_offsets` contributions point into the middle of strings
/// (`invalid string offset`), which is LLVM's and the linker's, not the program's.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn wasm_dwarf_describes_procedures_variables_and_types() {
    need_tools(&["llvm-dwarfdump"]);
    let dir = TempDir::new("debug-info-wasm-llvm");

    for width in WASM {
        describes(&dwarfdump().unwrap(), &wasm_module(&dir, "llvm", width));
    }
}

/// The same for the `direct` code generator's wasm modules, whose DWARF also verifies, and
/// whose line table covers the code: every procedure's first row lies inside it.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn direct_wasm_dwarf_describes_procedures_variables_and_types() {
    need_tools(&["llvm-dwarfdump"]);
    let tool = dwarfdump().unwrap();
    let dir = TempDir::new("debug-info-wasm-direct");

    for width in WASM {
        let module = wasm_module(&dir, "direct", width);

        if let Err(text) = verify(&tool, &module) {
            panic!("{width:?}: llvm-dwarfdump --verify failed:\n{text}");
        }

        describes(&tool, &module);

        let (_, info) = run_dwarfdump(&tool, &["--debug-info"], &module);
        let (_, lines) = run_dwarfdump(&tool, &["--debug-line"], &module);
        let rows: Vec<u64> = lines
            .lines()
            .filter(|l| l.starts_with("0x"))
            .filter_map(|l| {
                u64::from_str_radix(l.split_whitespace().next()?.trim_start_matches("0x"), 16).ok()
            })
            .collect();
        let hex = |l: &str| {
            let v = l.split('(').nth(1)?.trim_end_matches(')');

            u64::from_str_radix(v.trim_start_matches("0x"), 16).ok()
        };
        let mut low = None;
        let mut covered = 0;

        for l in info.lines() {
            if l.contains("DW_AT_low_pc") {
                low = hex(l);
            } else if l.contains("DW_AT_high_pc")
                && let (Some(start), Some(len)) = (low.take(), hex(l))
            {
                // `high_pc` is a length here.
                assert!(
                    rows.iter().any(|&r| r >= start && r < start + len),
                    "{width:?}: no line row in [{start:#x}, {:#x})",
                    start + len
                );
                covered += 1;
            }
        }

        assert!(
            covered > 3,
            "{width:?}: only {covered} procedures were checked"
        );
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn direct_wasm_no_debug_info_flag_omits_it() {
    need_tools(&["llvm-dwarfdump"]);
    let dir = TempDir::new("debug-info-wasm-off-direct");

    for width in WASM {
        let mut args = vec!["-backend", "direct", "-no_debug_info"];

        args.extend(width);

        let module = build_in(&dir, &format!("prog-{}.wasm", width[1]), &args, None, false);
        let (_, info) = run_dwarfdump(&dwarfdump().unwrap(), &["--debug-info"], &module);

        assert!(!info.contains("DW_TAG_compile_unit"), "{width:?}: {info}");
    }
}

#[cfg(not(windows))]
#[test]
fn direct_no_debug_info_flag_omits_it() {
    need_tools(&["llvm-dwarfdump"]);
    let (_dir, exe) = build(
        "debug-info-off-direct",
        "prog",
        &["-backend", "direct", "-no_debug_info"],
        None,
        true,
    );
    let (_, info) = run_dwarfdump(&dwarfdump().unwrap(), &["--debug-info"], &exe);

    assert!(!info.contains("DW_TAG_compile_unit"), "{info}");
}

/// A build that takes the bodies a first build kept (with their debug information) writes the DWARF
/// the first build wrote.
#[cfg(not(windows))]
#[test]
fn dwarf_of_a_build_that_takes_kept_bodies_is_the_dwarf_of_the_build_that_kept_them() {
    kept_bodies_write_the_same_dwarf(&[]);
}

/// The same when the build is divided into codegen units: which unit holds a function does not
/// depend on what only a build that ran `#modify` blocks still holds.
#[cfg(not(windows))]
#[test]
fn dwarf_of_a_divided_build_that_takes_kept_bodies_is_the_dwarf_of_the_build_that_kept_them() {
    kept_bodies_write_the_same_dwarf(&["-codegen_units", "4", "-backend", "llvm"]);
}

#[cfg(not(windows))]
fn kept_bodies_write_the_same_dwarf(extra: &[&str]) {
    let Some(tool) = dwarfdump() else {
        toolchain::unavailable(
            "`llvm-dwarfdump` is not installed",
            "install LLVM and point `LLVM_PREFIX` at it",
        );
        return;
    };
    let dir = TempDir::new("debug-info-cached");
    let cache = dir.join("cache");
    let cache = cache.to_str().unwrap();
    let dump = || {
        let mut args = vec!["-cache", cache, "-verbose"];

        args.extend_from_slice(extra);
        let exe = build_in(&dir, "prog", &args, None, true);
        let (_, info) = run_dwarfdump(&tool, &["--debug-info", "--debug-line"], &debug_file(&exe));

        // The build's own id is not part of what it describes, and neither is where the data of
        // the program lies: a build that takes the answer of a `#modify` block does not make the
        // variables the block's code ran with, which a build that ran it leaves in the data.
        info.lines()
            .filter(|line| {
                !line.contains("UUID")
                    && !line.contains("0x0000000000")
                    && !line.contains("DW_OP_addr")
            })
            .map(str::to_string)
            .collect::<Vec<_>>()
    };

    let cold = dump();
    let warm = dump();

    assert!(cold.len() > 100, "{} lines of DWARF", cold.len());
    assert_eq!(cold.len(), warm.len(), "lines of DWARF");

    for (a, b) in cold.iter().zip(&warm) {
        assert_eq!(a, b);
    }
}

#[test]
fn no_debug_info_flag_omits_it() {
    let (_dir, exe) = build("debug-info-off", "prog", &["-no_debug_info"], None, true);

    if cfg!(target_os = "macos") {
        assert!(!dsym(&exe).exists());
    } else if let Some(tool) = dwarfdump() {
        let (_, info) = run_dwarfdump(&tool, &["--debug-info"], &exe);

        assert!(!info.contains("DW_TAG_compile_unit"), "{info}");
    }
}

/// An unoptimized macOS build skips `dsymutil` and keeps its objects in `.build/` beside the
/// executable, which hold the DWARF the executable points to; stale objects of an earlier build
/// are removed. An optimized one collects the DWARF into a `.dSYM` and leaves no objects.
#[test]
fn macos_debug_builds_keep_objects_and_optimized_builds_write_a_dsym() {
    if !cfg!(target_os = "macos") {
        return;
    }

    let (dir, exe) = build("debug-info-objects", "prog", &[], None, false);
    let kept = exe.parent().unwrap().join(".build");

    assert!(!dsym(&exe).exists());
    assert!(kept.join("prog.o").exists());
    assert!(!exe.with_extension("o").exists());
    let stale = kept.join("prog.o.9.o");

    std::fs::write(&stale, b"").unwrap();
    build_in(&dir, "prog", &[], None, false);
    assert!(!stale.exists());
    let (_dir, exe) = build("debug-info-optimized", "prog", &["-O2"], None, false);

    assert!(dsym(&exe).exists());
    assert!(!exe.with_extension("o").exists());
    assert!(!exe.parent().unwrap().join(".build").exists());
}

/// `-intermediate_path` moves the objects an unoptimized macOS build keeps out of the
/// executable's directory, so nothing but the program lands beside it.
#[test]
fn intermediate_path_holds_the_kept_objects() {
    if !cfg!(target_os = "macos") {
        return;
    }

    let dir = TempDir::new("debug-info-intermediate");
    let objects = dir.join("objects");
    let exe = build_in(
        &dir,
        "prog",
        &["-intermediate_path", objects.to_str().unwrap()],
        None,
        false,
    );

    assert!(objects.join("prog.o").exists());
    assert!(!exe.parent().unwrap().join(".build").exists());
    assert!(!exe.with_extension("o").exists());
}

/// The same for the `direct` code generator.
// Windows builds carry CodeView instead (`msvc_builds_write_a_pdb`, `jaic-cranelift`'s
// `tests/codeview.rs`).
#[test]
#[cfg(not(windows))]
fn direct_dwarf_of_a_large_program_has_several_valid_units() {
    need_tools(&["llvm-dwarfdump"]);
    let tool = dwarfdump().unwrap();
    let dir = TempDir::new("debug-info-direct-units");
    let mut source = String::from("#import \"Basic\";\n");

    for i in 0..1500 {
        source.push_str(&format!(
            "step_{i} :: (x: s64) -> s64 {{ y := x + {i}; return y; }}\n"
        ));
    }

    source.push_str("main :: () { total := 0;\n");

    for i in 0..1500 {
        source.push_str(&format!("total += step_{i}(total);\n"));
    }

    source.push_str("print(\"%\\n\", total); }\n");
    std::fs::write(dir.join("main.jai"), source).unwrap();

    let exe = dir.join("prog");
    let out = jaic!()
        .arg(dir.join("main.jai"))
        .arg("-exe")
        .arg(&exe)
        .args(["-backend", "direct"])
        .env("JAIC_PROGRESS", "plain")
        .env("JAIC_DSYM", "1")
        .current_dir(&*dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "build failed: {stderr}");
    assert!(
        test_support::status::backend(&stderr).is_some_and(|b| b.starts_with("direct")),
        "{stderr}"
    );

    let file = debug_file(&exe);

    if let Err(text) = verify(&tool, &file) {
        panic!("llvm-dwarfdump --verify failed:\n{text}");
    }

    let (_, info) = run_dwarfdump(&tool, &["--debug-info"], &file);

    assert!(info.matches("DW_TAG_compile_unit").count() >= 2, "{info}");

    for name in ["step_0", "step_749", "step_1499", "main"] {
        assert!(
            info.contains(&format!("DW_AT_name\t(\"{name}\")")),
            "no {name}"
        );
    }

    let run = Command::new(&exe).output().unwrap();

    assert!(run.status.success());

    // A breakpoint in a procedure of the last unit and one of the first both resolve.
    if !lldb_available() {
        return;
    }

    let mut lldb = toolchain::command("lldb");
    let Some(out) = test_support::process::output_within(
        lldb.arg("--no-lldbinit")
            .arg("--batch")
            .args([
                "-o",
                "b step_1400",
                "-o",
                "b step_3",
                "-o",
                "run",
                "-o",
                "bt",
            ])
            .args(["-o", "continue", "-o", "bt"])
            .arg(&exe),
        LLDB_LIMIT,
    ) else {
        panic!("lldb did not finish the debug session in {LLDB_LIMIT:?}");
    };
    let text = String::from_utf8_lossy(&out.stdout);

    if text.contains("error: process launch failed") {
        toolchain::skip("lldb cannot launch processes here");
        return;
    }

    for expected in ["`step_3(x=", "`step_1400(x="] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }
}

/// How long lldb gets to run the debug session; without permission to debug it can wait forever.
#[cfg(not(windows))]
const LLDB_LIMIT: std::time::Duration = std::time::Duration::from_secs(120);

#[cfg(not(windows))]
fn lldb_available() -> bool {
    toolchain::command("lldb")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Breakpoints by `file:line` in both files, backtraces with Jai names and locations,
/// and variables of many types, through a real debugger. Windows builds carry `CodeView`, which
/// these sessions do not read (`msvc_builds_write_a_pdb` covers it).
#[test]
#[cfg(not(windows))]
fn lldb_breakpoints_backtraces_and_variables() {
    lldb_session("debug-info-lldb", "llvm");
}

/// The same for the Cranelift code generator's DWARF.
#[test]
#[cfg(all(feature = "llvm", not(windows)))]
fn cranelift_lldb_breakpoints_backtraces_and_variables() {
    lldb_session("debug-info-lldb-cranelift", "cranelift");
}

/// The same for the `direct` code generator's DWARF.
#[test]
#[cfg(not(windows))]
fn direct_lldb_breakpoints_backtraces_and_variables() {
    need_tools(&["lldb"]);
    lldb_session("debug-info-lldb-direct", "direct");
}

#[cfg(not(windows))]
fn lldb_session(dir: &str, backend: &str) {
    if !lldb_available() {
        toolchain::unavailable(
            "`lldb` is not installed",
            "install it (Debian: `apt install lldb`)",
        );
        return;
    }

    let (_dir, exe) = build(dir, "prog", &["-backend", backend], None, false);
    // Without permission to debug, lldb can wait forever: run the program under it once, plainly,
    // and skip only when that fails or hangs, where debuggers are not required. A hang after this is a failure.
    let mut plain = toolchain::command("lldb");
    let launched = test_support::process::output_within(
        plain
            .args(["--no-lldbinit", "--batch", "-o", "run"])
            .arg(&exe),
        LLDB_LIMIT,
    );

    match launched {
        None => {
            toolchain::debugger_unavailable(
                &format!("lldb could not run a program in {LLDB_LIMIT:?}"),
                "give it debugger access (Linux: `sysctl kernel.yama.ptrace_scope=0`)",
            );
            return;
        }
        Some(out)
            if String::from_utf8_lossy(&out.stdout).contains("error: process launch failed") =>
        {
            toolchain::debugger_unavailable(
                "lldb cannot launch processes here",
                "give it debugger access (Linux: `sysctl kernel.yama.ptrace_scope=0`)",
            );
            return;
        }
        Some(_) => {}
    }

    let mut lldb = toolchain::command("lldb");
    // User startup scripts/formatters are outside the compiler's test inputs.
    let Some(out) = test_support::process::output_within(
        lldb.arg("--no-lldbinit")
            .arg("--batch")
            .args(["-o", "b shapes.jai:25", "-o", "b main.jai:27", "-o", "run"])
            .args(["-o", "bt", "-o", "frame variable"])
            .args(["-o", "breakpoint delete 1", "-o", "continue"])
            .args(["-o", "frame variable", "-o", "p counter", "-o", "p *p"])
            .arg(&exe),
        LLDB_LIMIT,
    ) else {
        panic!("lldb did not finish the debug session in {LLDB_LIMIT:?}");
    };
    let text = String::from_utf8_lossy(&out.stdout).into_owned();

    if text.contains("error: process launch failed") {
        toolchain::skip(&format!("lldb cannot launch processes here:\n{text}"));
        return;
    }

    // In the polymorphic procedure, called from main (multi-file backtrace).
    let at_first = text
        .split("breakpoint delete")
        .next()
        .unwrap_or_default()
        .to_string();

    for expected in [
        "total_of(xs=",
        "at shapes.jai:25",
        "main at main.jai:23",
        "(s64) it = 10",
        "(s64) it_index = 0",
        "(s64) total = 0",
    ] {
        assert!(
            at_first.contains(expected),
            "missing {expected:?} in:\n{text}"
        );
    }

    let at_second = text.split("breakpoint delete").nth(1).unwrap_or_default();

    for expected in [
        "at main.jai:27",
        "(s64) a = 42",
        "(float64) b = 3.5",
        "(bool) flag = true",
        "\"hello\"",
        "(Vec2) v = (x = 1, y = 2)",
        "(Color) c = GREEN",
        "(s64) inner = 43",
        "(s64) s = 60",
        "(float32) f = 4",
        "(s64) 7",
        "(s64) 42",
    ] {
        assert!(
            at_second.contains(expected),
            "missing {expected:?} in:\n{text}"
        );
    }
}

/// cdb on a build of each backend: breakpoints by `file:line` in both files, a step over a line,
/// backtraces with Jai names and locations, and variables, all read from the PDB.
#[test]
#[cfg(windows)]
fn cdb_breaks_by_line_steps_backtraces_and_reads_variables() {
    let Some(cdb) = toolchain::debugger("cdb") else {
        return;
    };
    let mut backends = vec!["llvm"];

    if jaic_cranelift::supports(jaic::target::Target::host()) {
        backends.push("cranelift");
    }

    backends.push("direct");

    for backend in backends {
        let (dir, exe) = build(
            &format!("debug-info-cdb-{backend}"),
            "prog.exe",
            &["-backend", backend],
            None,
            false,
        );
        let commands = [
            // Source mode: `p` steps a line. `-lines` below loads the lines.
            "l+t",
            "l+s",
            "bp `shapes.jai:18`",
            "bp `main.jai:27`",
            "g",
            ".echo == first",
            "kn 3",
            "dv /t",
            "dx v",
            "dx k",
            "p",
            ".echo == stepped",
            "kn 1",
            "dx r",
            "bc 0",
            "g",
            ".echo == second",
            "kn 2",
            "dv /t",
            "dx a",
            "dx b",
            "dx flag",
            "dx name",
            "dx v",
            "dx c",
            "dx inner",
            "dx s",
            "dx f",
            "dx counter",
            "dx *p",
            "q",
        ];
        let mut session = Command::new(&cdb);

        session
            .arg("-lines")
            .arg("-c")
            .arg(commands.join("; "))
            .arg(&exe)
            .current_dir(&*dir);

        let Some(out) = test_support::process::output_within(&mut session, CDB_LIMIT) else {
            panic!("cdb did not finish the {backend} session in {CDB_LIMIT:?}");
        };

        check_cdb(backend, &String::from_utf8_lossy(&out.stdout));
    }
}

/// What the session above must show for every backend: cdb echoes `== first`, `== stepped` and
/// `== second` between its stops.
#[cfg(windows)]
fn check_cdb(backend: &str, output: &str) {
    // cdb pads names into columns: one space is enough to compare.
    let text = output
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n");
    let section = |from: &str, to: &str| {
        text.split_once(&format!("\n{from}\n"))
            .and_then(|(_, rest)| rest.split_once(to))
            .map_or_else(
                || panic!("no {from:?} stop in the {backend} session:\n{output}"),
                |(section, _)| section.to_owned(),
            )
    };
    let stops = [
        (
            section("== first", "\n== stepped\n"),
            &[
                "prog!scale+",
                "shapes.jai @ 18]",
                "main.jai @ 22]",
                "x : 1.000000 [Type: float]",
                "y : 2.000000 [Type: float]",
                "k : 2.000000 [Type: float]",
            ][..],
        ),
        (
            section("== stepped", "\n== second\n"),
            &[
                "shapes.jai @ 19]",
                "x : 2.000000 [Type: float]",
                "y : 4.000000 [Type: float]",
            ][..],
        ),
        (
            section("== second", "\nquit:"),
            &[
                "prog!main+",
                "main.jai @ 27]",
                "a : 42 [Type: __int64]",
                "b : 3.500000 [Type: double]",
                "flag : true [Type: bool]",
                "name : \"hello\" [Type: string]",
                "c : GREEN (0x1) [Type: Color]",
                "inner : 43 [Type: __int64]",
                "s : 60 [Type: __int64]",
                "f : 4.000000 [Type: float]",
                "counter : 7 [Type: __int64]",
                "*p : 42 [Type: __int64]",
            ][..],
        ),
    ];

    for (shown, expected) in stops {
        for line in expected {
            assert!(
                shown.contains(line),
                "missing {line:?} in the {backend} session:\n{output}"
            );
        }
    }
}

/// How long cdb gets to run one session.
#[cfg(windows)]
const CDB_LIMIT: std::time::Duration = std::time::Duration::from_secs(240);

/// gdb on a `-backend direct` build.
#[test]
#[cfg(target_os = "linux")]
fn direct_gdb_breaks_by_line_steps_and_backtraces() {
    need_tools(&["gdb"]);
    check_gdb("direct");
}

/// The same for LLVM's.
#[test]
#[cfg(all(feature = "llvm", target_os = "linux"))]
fn gdb_breaks_by_line_steps_and_backtraces() {
    check_gdb("llvm");
}

/// gdb on a build: breakpoints by `file:line` in both files, `next`, and backtraces with Jai
/// names and lines.
#[cfg(target_os = "linux")]
fn check_gdb(backend: &str) {
    let procedure = "total_of (xs=...) at shapes.jai:25";

    let gdb = || {
        let mut command = Command::new("gdb");

        command.args(["--nx", "--batch"]);
        command
    };

    if !gdb()
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        toolchain::unavailable(
            "`gdb` is not installed",
            "install it (Debian: `apt install gdb`)",
        );
        return;
    }

    let (_dir, exe) = build(
        &format!("debug-info-gdb-{backend}"),
        "prog",
        &["-backend", backend],
        None,
        false,
    );
    let mut session = gdb();
    let Some(out) = test_support::process::output_within(
        session
            .args([
                "-ex",
                "break shapes.jai:25",
                "-ex",
                "run",
                "-ex",
                "bt",
                "-ex",
                "next",
            ])
            .args([
                "-ex",
                "delete 1",
                "-ex",
                "break main.jai:27",
                "-ex",
                "continue",
            ])
            .args(["-ex", "bt", "-ex", "next", "-ex", "print counter"])
            .arg(&exe),
        LLDB_LIMIT,
    ) else {
        panic!("gdb did not finish the debug session in {LLDB_LIMIT:?}");
    };
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();

    text.push_str(&String::from_utf8_lossy(&out.stderr));
    // Some descriptions name a file by its whole path.
    let fixtures = fixture().parent().unwrap().canonicalize().unwrap();
    let text = text.replace(&format!("{}/", fixtures.display()), "");

    if text.contains("ptrace: Operation not permitted") || text.contains("Couldn't get registers") {
        toolchain::skip(&format!("gdb cannot trace processes here:\n{text}"));
        return;
    }

    // gdb reads the debug information without complaint, and places no code of the compiler's own
    // entry shim, which has no file, in one of the program's.
    assert!(!text.contains("warning:"), "{text}");
    assert!(
        !text
            .lines()
            .any(|line| line.contains("in __entry_point") && line.contains(" at ")),
        "{text}"
    );

    // gdb does not echo its commands: the second breakpoint's line divides the session.
    let (first, second) = text.split_once("Breakpoint 2 at").unwrap_or((&text, ""));

    for expected in [
        procedure,
        "in main () at",
        "main.jai:23",
        "24\t    for xs {",
    ] {
        assert!(first.contains(expected), "missing {expected:?} in:\n{text}");
    }

    // A global is known by the name the program gives it.
    for expected in [
        "main () at",
        "main.jai:27",
        "29\t    counter += 1;",
        "$1 = ",
    ] {
        assert!(
            second.contains(expected),
            "missing {expected:?} in:\n{text}"
        );
    }
}

/// A breakpoint inside a `#expand` body shows the locals of the procedure that called the macro
/// and the locals the body declares.
#[test]
#[cfg(not(windows))]
fn lldb_shows_caller_locals_inside_a_macro_expansion() {
    macro_locals_session("debug-info-macro-llvm", "llvm");
}

/// The same for the Cranelift code generator's DWARF.
#[test]
#[cfg(all(feature = "llvm", not(windows)))]
fn cranelift_lldb_shows_caller_locals_inside_a_macro_expansion() {
    macro_locals_session("debug-info-macro-cranelift", "cranelift");
}

/// The same for the `direct` code generator's DWARF.
#[test]
#[cfg(not(windows))]
fn direct_lldb_shows_caller_locals_inside_a_macro_expansion() {
    need_tools(&["lldb"]);
    macro_locals_session("debug-info-macro-direct", "direct");
}

#[cfg(not(windows))]
fn macro_locals_session(dir: &str, backend: &str) {
    if !lldb_available() {
        toolchain::unavailable(
            "`lldb` is not installed",
            "install it (Debian: `apt install lldb`)",
        );
        return;
    }

    let dir = TempDir::new(dir);
    let exe = build_source(
        &dir,
        &fixture_named("macro_locals.jai"),
        "prog",
        &["-backend", backend],
        None,
        false,
    );
    let mut lldb = toolchain::command("lldb");
    let Some(out) = test_support::process::output_within(
        lldb.arg("--no-lldbinit")
            .arg("--batch")
            .args([
                "-o",
                "b macro_locals.jai:6",
                "-o",
                "run",
                "-o",
                "frame variable",
            ])
            .arg(&exe),
        LLDB_LIMIT,
    ) else {
        panic!("lldb did not finish the debug session in {LLDB_LIMIT:?}");
    };
    let text = String::from_utf8_lossy(&out.stdout).into_owned();

    if text.contains("error: process launch failed") {
        toolchain::skip(&format!("lldb cannot launch processes here:\n{text}"));
        return;
    }

    for expected in ["(s64) depth = 1", "\"first\"", "(s64) mine = 7"] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }
}
