//! `jaic -os wasm`: wasm64 modules linked by wasm-ld, run under node's WASI
//! (docs/targets/wasm-target.md). Each test is skipped, with a note, when node or wasm-ld is
//! missing, except on CI (`CI` is set), where a missing tool fails.
use std::path::Path;
use std::process::{Command, Output, Stdio};

use test_support::{TempDir, toolchain};

use super::checks::{NEGATIVE_COUNT_INDICES, negative_count_program, negative_count_report};
use super::{corpus_cases, matches, repo_root};

mod web;

/// `node` with the flags our modules need (see [`toolchain::node`]); `None`, after a note, when
/// node is missing.
fn node() -> Option<Command> {
    toolchain::node()
}

/// Runs `jaic` with `args` in `dir`. `None` (the test is skipped) when there is no node or no
/// `wasm-ld` and the host is not CI.
fn jaic(dir: &Path, args: &[&str]) -> Option<Output> {
    node()?;

    if !toolchain::buildable("wasm64-unknown-unknown") {
        return None;
    }

    let output = test_support::jaic!()
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "jaic {args:?} failed:\n{stderr}");
    Some(output)
}

/// Runs a WASI command module through `tools/wasi_run.ts`, with `stdin` as its input.
fn wasi_run(module: &Path, args: &[&str], stdin: &str) -> Output {
    let mut child = node()
        .unwrap()
        .arg(repo_root().join("tools/wasi_run.ts"))
        .arg(module)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A module's imports as `module.name`, sorted.
fn imports(module: &Path) -> Vec<String> {
    let script = "const m = new WebAssembly.Module(require('fs').readFileSync(process.argv[1]));\
                  console.log(WebAssembly.Module.imports(m).map(i => i.module + '.' + i.name).sort().join('\\n'));";
    let output = node()
        .unwrap()
        .args(["--input-type=commonjs", "-e", script])
        .arg(module)
        .output()
        .unwrap();

    assert!(output.status.success(), "{}", text(&output.stderr));
    text(&output.stdout).lines().map(str::to_string).collect()
}

/// Hello world under WASI: stdout, stderr, stdin, arguments, the environment and the exit code
/// all go through `wasi_snapshot_preview1`, the only module the program imports.
/// As `native::checks::a_negative_count_fails_every_index`, for the wasm builds of LLVM and
/// direct.
#[test]
fn wasm_a_negative_count_fails_every_index() {
    let dir = TempDir::new("wasm-negative-count");

    for index in NEGATIVE_COUNT_INDICES {
        std::fs::write(dir.join("neg.jai"), negative_count_program(index)).unwrap();

        for backend in ["llvm", "direct"] {
            let args = [
                "neg.jai", "-os", "wasm", "-backend", backend, "-exe", "neg.wasm",
            ];

            if jaic(dir.path(), &args).is_none() {
                return;
            }

            let checked = wasi_run(&dir.join("neg.wasm"), &[], "");
            let report = format!("neg.jai:8: error: {}", negative_count_report(index));

            assert!(!checked.status.success(), "{backend}, index {index}");
            assert!(
                text(&checked.stderr).contains(&report),
                "{backend}, index {index}: {:?}",
                text(&checked.stderr)
            );

            let mut release = args.to_vec();

            release.push("-no_runtime_checks");
            jaic(dir.path(), &release);
            let ran = wasi_run(&dir.join("neg.wasm"), &[], "");

            assert!(
                ran.status.success(),
                "{backend} without checks, index {index}"
            );
            assert_eq!(
                text(&ran.stdout),
                format!("read {}\n", 5 + index),
                "{backend}"
            );
        }
    }
}

#[test]
fn wasm_hello_reads_stdin_and_exits_with_its_status() {
    let dir = TempDir::new("wasm-hello");

    std::fs::write(
        dir.join("hello.jai"),
        r#"#import "Basic";
libc :: #system_library "libc";
c_read :: (fd: s32, buffer: *void, count: u64) -> s64 #foreign libc "read";
c_write :: (fd: s32, buffer: *void, count: u64) -> s64 #foreign libc "write";
c_getenv :: (name: *u8) -> *u8 #foreign libc "getenv";
main :: () {
    args := get_command_line_arguments();
    print("hello % from %\n", args.count - 1, OS);
    buffer: [64] u8;
    count := c_read(0, buffer.data, buffer.count);
    print("read %\n", to_string(buffer.data, count));
    print("env %\n", to_string(c_getenv("JAIC_WASM_TEST")));
    c_write(2, "to stderr\n".data, 10);
    exit(cast(s32) args.count + 40);
}
"#,
    )
    .unwrap();

    if jaic(&dir, &["hello.jai", "-os", "wasm", "-exe", "hello.wasm"]).is_none() {
        return;
    }

    let module = dir.join("hello.wasm");

    assert_eq!(&std::fs::read(&module).unwrap()[..4], b"\0asm");
    let mut run = node().unwrap();
    let output = run
        .arg(repo_root().join("tools/wasi_run.ts"))
        .arg(&module)
        .args(["one", "two"])
        .env("JAIC_WASM_TEST", "set")
        .stdin(Stdio::null())
        .output()
        .unwrap();

    assert_eq!(text(&output.stdout), "hello 2 from WASM\nread \nenv set\n");
    assert_eq!(text(&output.stderr), "to stderr\n");
    assert_eq!(output.status.code(), Some(43));
    let piped = wasi_run(&module, &[], "piped");

    assert!(text(&piped.stdout).contains("read piped\n"));
    assert_eq!(piped.status.code(), Some(41));

    for import in imports(&module) {
        assert!(
            import.starts_with("wasi_snapshot_preview1."),
            "unexpected import {import}"
        );
    }
}

/// Hash tables, a million-element sort and string building: the `Wasi_Runtime` heap grows the
/// memory well past its first pages.
#[test]
fn wasm_allocation_heavy_program() {
    let dir = TempDir::new("wasm-program");
    let source = repo_root().join("tests/compiler/native/wasm/program.jai");
    let source = source.to_str().unwrap();
    let module = dir.join("program.wasm");

    for opt in ["-O0", "-O2"] {
        if jaic(
            &dir,
            &[source, "-os", "wasm", opt, "-exe", module.to_str().unwrap()],
        )
        .is_none()
        {
            return;
        }

        let output = wasi_run(&dir.join("program.wasm"), &["a", "b"], "");

        assert_eq!(
            text(&output.stdout),
            "arg 1: a\narg 2: b\nOS WASM CPU CUSTOM pointer 8 bytes\ntable 10000 149985000\n\
             sorted 1000000 0 999\ntext 1890 501\nfloat 6.5 1.414214\n",
            "{opt}: {}",
            text(&output.stderr)
        );
        assert_eq!(output.status.code(), Some(2), "{opt}");
    }
}

/// Playground examples as WASI commands: the threads example runs on green threads
/// (docs/targets/wasm-target.md), the files example reads its own folder, and all print what the
/// browser prints. The WebGPU imports are left unresolved (`--unknown-imports-trap`);
/// `Wasi_Runtime`'s `jai_host_provides` says there is no page, so the GPU example skips itself
/// without calling them.
#[test]
fn wasm_examples_run_as_wasi_commands() {
    // The files example reads its own folder through `#filepath`, which on a Windows host is a
    // drive path (`D:/...`); a WASI module has no drive letters, so it cannot open it there.
    if cfg!(windows) {
        return;
    }

    let examples: serde_json::Value = serde_json::from_slice(
        &std::fs::read(repo_root().join("tests/corpus/examples.json")).unwrap(),
    )
    .unwrap();

    for id in ["threads", "files", "raymarch-gpu"] {
        let case = examples["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap();
        let folder = repo_root().join("examples").join(id);
        let dir = TempDir::new(&format!("wasm-example-{id}"));
        let module = dir.join(format!("{id}.wasm"));
        let main = folder.join("main.jai");

        if jaic(
            &folder,
            &[
                main.to_str().unwrap(),
                "-os",
                "wasm",
                "-exe",
                module.to_str().unwrap(),
            ],
        )
        .is_none()
        {
            return;
        }

        let output = node()
            .unwrap()
            .arg(repo_root().join("tools/wasi_run.ts"))
            .arg("--unknown-imports-trap")
            .arg(&module)
            .current_dir(&folder)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stdout = text(&output.stdout);

        assert_eq!(
            output.status.code(),
            Some(0),
            "{id}: {stdout}{}",
            text(&output.stderr)
        );

        for line in case["stdout_contains"].as_array().unwrap() {
            let line = line.as_str().unwrap();

            assert!(
                stdout.contains(line),
                "{id}: missing {line:?} in:\n{stdout}"
            );
        }
    }
}

/// The WebGPU examples that run in a page build for the 32-bit web target, where the C `size_t`
/// of `wgpuQueueWriteBuffer` and its kin is 32 bits wide (the other tests here build 64-bit
/// modules, which accept a 64-bit size).
#[test]
fn webgpu_examples_build_for_the_web() {
    if !toolchain::buildable("wasm32-unknown-web") {
        return;
    }

    for (id, main) in [("textured-cube", "main.jai"), ("raymarch-gpu", "main.jai")] {
        let folder = repo_root().join("examples").join(id);
        let dir = TempDir::new(&format!("web-example-{id}"));
        let module = dir.join(format!("{id}.wasm"));

        let output = test_support::jaic!()
            .args([main, "-target", "wasm32-unknown-web", "-exe"])
            .arg(&module)
            .current_dir(&folder)
            .output()
            .unwrap();

        assert!(output.status.success(), "{id}: {}", text(&output.stderr));
        assert!(module.exists(), "{id}: no module was written");
    }
}

/// The runner maps the virtual temporary directory to actual configured host
/// storage, including writes and subsequent reads from emitted WASI programs.
#[test]
fn wasm_temporary_directory_maps_real_host_storage() {
    let dir = TempDir::new("wasm-temporary-directory");
    let temporary = dir.join("host-temporary");

    std::fs::create_dir(&temporary).unwrap();
    std::fs::write(
        dir.join("temporary.jai"),
        r#"#import "Basic";
#import "File";
main :: () {
    args := get_command_line_arguments();
    assert(args.count == 2);
    path := tprint("/tmp/%", args[1]);
    assert(write_entire_file(path, "actual host temporary bytes"));
    text, ok := read_entire_file(path);
    assert(ok && text == "actual host temporary bytes");
    free(text);
}
"#,
    )
    .unwrap();

    for (flag, name) in [("-O0", "unoptimized"), ("-O2", "optimized")] {
        if jaic(
            &dir,
            &[
                "temporary.jai",
                "-os",
                "wasm",
                flag,
                "-exe",
                "temporary.wasm",
            ],
        )
        .is_none()
        {
            return;
        }

        let file_name = format!("{name}-temporary.txt");
        let output = node()
            .unwrap()
            .arg(repo_root().join("tools/wasi_run.ts"))
            .arg(dir.join("temporary.wasm"))
            .arg(&file_name)
            .env("TMPDIR", &temporary)
            .env("TMP", &temporary)
            .env("TEMP", &temporary)
            .current_dir(&dir)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}{}",
            text(&output.stdout),
            text(&output.stderr)
        );
        assert_eq!(
            std::fs::read(temporary.join(&file_name)).unwrap(),
            b"actual host temporary bytes"
        );
        std::fs::remove_file(temporary.join(file_name)).unwrap();
    }
}

/// A build with a `+Plugin` is compiled by a generated metaprogram, which must give the program's
/// workspace the WASI triple that was asked for, wasm32 or wasm64, so the runtime of that width
/// is added.
#[test]
fn a_plugin_build_gets_the_wasi_runtime_of_its_target() {
    let dir = TempDir::new("wasm-plugin-runtime");

    std::fs::write(
        dir.join("main.jai"),
        "#import \"Basic\";\nmain :: () { print(\"hello %\\n\", size_of(*void)); }\n",
    )
    .unwrap();

    for (target, pointer_bytes) in [("wasm32-wasi", 4), ("wasm64-unknown-wasi", 8)] {
        let module = dir.join(format!("{target}.wasm"));
        let args = [
            "main.jai",
            "-target",
            target,
            "-exe",
            module.to_str().unwrap(),
            "+Check",
        ];

        if jaic(&dir, &args).is_none() {
            return;
        }

        let output = wasi_run(&module, &[], "");

        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert_eq!(text(&output.stdout), format!("hello {pointer_bytes}\n"));
    }
}

/// Private runtime hooks keep real cooperative scheduling coverage independent
/// of the public Thread module's legitimate desktop/Android target guard.
#[test]
fn threads_runtime_provider_runs_as_wasi_with_real_workers() {
    let dir = TempDir::new("wasm-threads-runtime");
    let source = repo_root().join("tests/compiler/language/threads-runtime/main.jai");
    // wasm32 places `Green_Control`'s pointers at 4 bytes, so its offsets differ from wasm64's.
    let runs = [("-os", "wasm"), ("-target", "wasm32-wasi")]
        .into_iter()
        .flat_map(|target| [(target, "-O0"), (target, "-O2")]);

    for ((option, target), flag) in runs {
        let module = dir.join(format!("{target}{flag}.wasm"));

        // Skipped, with a note, without node or wasm-ld, like the other tests of this file.
        if jaic(
            &dir,
            &[
                source.to_str().unwrap(),
                option,
                target,
                flag,
                "-exe",
                module.to_str().unwrap(),
            ],
        )
        .is_none()
        {
            return;
        }

        let output = wasi_run(&module, &[], "");
        let stdout = text(&output.stdout);

        assert_eq!(
            output.status.code(),
            Some(0),
            "{stdout}{}",
            text(&output.stderr)
        );
        // The prime counts of each slice and the squares the consumer received; the
        // surrounding wording is the program's own.
        assert!(
            stdout.contains("168 135 127 120 119 114 117 107"),
            "{stdout}"
        );
        assert!(stdout.contains("1 4 9 16 25 36 49 64 81 100"), "{stdout}");
        assert!(stdout.contains("385"), "{stdout}");
    }
}

/// The same threads with `-backend direct`: the green-thread rewrite runs before direct's wasm
/// lowering too, and the loops a rewinding procedure jumps into get one way in (without it the
/// runtime cannot start a thread and the program stops at its first `pthread_create`).
#[test]
fn direct_threads_runtime_provider_runs_as_wasi_with_real_workers() {
    let dir = TempDir::new("wasm-threads-runtime-direct");
    let source = repo_root().join("tests/compiler/language/threads-runtime/main.jai");

    for (option, target) in [("-os", "wasm"), ("-target", "wasm32-wasi")] {
        let module = dir.join(format!("{target}.wasm"));

        // Skipped, with a note, without node or wasm-ld, like the other tests of this file.
        if jaic(
            &dir,
            &[
                source.to_str().unwrap(),
                option,
                target,
                "-backend",
                "direct",
                "-exe",
                module.to_str().unwrap(),
            ],
        )
        .is_none()
        {
            return;
        }

        let output = wasi_run(&module, &[], "");
        let stdout = text(&output.stdout);

        assert_eq!(
            output.status.code(),
            Some(0),
            "{target}: {stdout}{}",
            text(&output.stderr)
        );
        assert!(
            stdout.contains("168 135 127 120 119 114 117 107"),
            "{stdout}"
        );
        assert!(stdout.contains("1 4 9 16 25 36 49 64 81 100"), "{stdout}");
    }
}

/// Compiles the C `sources` for `cpu` (`wasm32` or `wasm64`) with `flags` into the archive
/// `out/native-libs/wasm-<cpu>/lib<name>.a` under `dir`, where a build with `JACKET_OUTPUT_DIR`
/// set to `dir/out` finds it. `false` (the test is skipped) when the pinned LLVM is missing.
fn c_archive(dir: &Path, sources: &[&Path], flags: &[&str], name: &str, cpu: &str) -> bool {
    let (Some(clang), Some(ar)) = (
        toolchain::require_pinned_llvm("clang"),
        toolchain::require_pinned_llvm("llvm-ar"),
    ) else {
        return false;
    };
    let libs = dir.join(format!("out/native-libs/wasm-{cpu}"));
    let mut objects = Vec::new();

    std::fs::create_dir_all(&libs).unwrap();

    for (i, source) in sources.iter().enumerate() {
        // Not beside the program, where jaic would link `<name>.o` as the library's own object.
        let object = dir.join(format!("out/{name}-{cpu}-{i}.o"));
        let compile = Command::new(&clang)
            .arg(format!("--target={cpu}"))
            .args(["-O2", "-ffreestanding", "-nostdlib"])
            .args(flags)
            .arg("-c")
            .arg(source)
            .arg("-o")
            .arg(&object)
            .output()
            .unwrap();

        assert!(compile.status.success(), "{}", text(&compile.stderr));
        objects.push(object);
    }

    let archive = Command::new(ar)
        .arg("rcs")
        .arg(libs.join(format!("lib{name}.a")))
        .args(&objects)
        .output()
        .unwrap();

    assert!(archive.status.success(), "{}", text(&archive.stderr));
    true
}

/// Builds `program` for `triple` with `dir/out` as the output folder, so it links the archives
/// [`c_archive`] put there. `None` (skipped) without node or wasm-ld.
fn build_with_archives(dir: &Path, program: &Path, triple: &str) -> Option<std::path::PathBuf> {
    if node().is_none() || !toolchain::buildable(triple) {
        return None;
    }

    let module = dir.join(format!("{triple}.wasm"));
    let build = test_support::jaic!()
        .arg(program)
        .args(["-target", triple, "-exe"])
        .arg(&module)
        .env("JACKET_OUTPUT_DIR", dir.join("out"))
        .current_dir(dir)
        .output()
        .unwrap();

    assert!(build.status.success(), "{}", text(&build.stderr));
    Some(module)
}

/// A wasm program links a C library built for its memory width from that target's `native-libs`
/// folder (`wasm-wasm32` here), the way cross builds link theirs, and its C calls reach the
/// runtime's C functions (`strlen`).
#[test]
fn a_wasm_program_links_a_c_library_built_for_its_target() {
    let dir = TempDir::new("wasm-native-lib");

    std::fs::write(
        dir.join("measure.c"),
        "unsigned long strlen(const char *s);\nint measure(const char *s) { return (int) strlen(s) * 10; }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("main.jai"),
        "#import \"Basic\";\n\nmeasure_lib :: #library,system \"measure\";\nmeasure :: (s: *u8) -> s32 #foreign measure_lib;\n\nmain :: () {\n    print(\"%\\n\", measure(\"wasm\"));\n}\n",
    )
    .unwrap();

    if !c_archive(&dir, &[&dir.join("measure.c")], &[], "measure", "wasm32") {
        return;
    }

    let Some(module) = build_with_archives(&dir, &dir.join("main.jai"), "wasm32-unknown-wasi")
    else {
        return;
    };

    assert!(
        !imports(&module).iter().any(|i| i.ends_with(".measure")),
        "measure is linked, not imported: {:?}",
        imports(&module)
    );

    let run = wasi_run(&module, &[], "");

    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "40\n");
}

/// C code linked into a wasm program gets the C library's string, search and sort functions from
/// the runtime (`stdlib/internal/wasi-runtime/strings.jai`), at either memory width, and its
/// `memcmp` is the one the program's own `memcmp` calls:
/// `tests/compiler/native/wasm/c_strings.c` checks each.
#[test]
fn c_code_in_a_wasm_program_gets_the_string_functions() {
    let wasm = repo_root().join("tests/compiler/native/wasm");

    for (cpu, triple) in [
        ("wasm32", "wasm32-unknown-wasi"),
        ("wasm64", "wasm64-unknown-wasi"),
    ] {
        let dir = TempDir::new("wasm-c-strings");

        if !c_archive(&dir, &[&wasm.join("c_strings.c")], &[], "c_strings", cpu) {
            return;
        }

        let Some(module) = build_with_archives(&dir, &wasm.join("c_strings.jai"), triple) else {
            return;
        };
        let run = wasi_run(&module, &[], "");

        assert!(run.status.success(), "{triple}: {}", text(&run.stderr));
        assert_eq!(text(&run.stdout), "all passed\n", "{triple}");
    }
}

/// A metaprogram targets wasm the way it would in Jai: `os_target` .WASM, `cpu_target` .CUSTOM,
/// an LLVM triple and features, and extra wasm-ld arguments.
#[test]
fn wasm_build_options_from_a_metaprogram() {
    let dir = TempDir::new("wasm-metaprogram");

    for name in ["build_wasi.jai", "program.jai"] {
        std::fs::copy(
            repo_root().join("tests/compiler/native/wasm").join(name),
            dir.join(name),
        )
        .unwrap();
    }

    if jaic(&dir, &["-backend", "llvm", "build_wasi.jai"]).is_none() {
        return;
    }

    let output = wasi_run(&dir.join("program.wasm"), &[], "");

    assert!(
        text(&output.stdout).contains("sorted 1000000 0 999\n"),
        "{}{}",
        text(&output.stdout),
        text(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(0));
}

/// Without "wasi" in the triple there is no runtime: `#foreign` procedures without a library
/// import from "env", a `#system_library` names its own import module, and `#program_export`
/// procedures are the module's exports, called by the host.
#[test]
fn wasm_bare_module_imports_and_exports() {
    let dir = TempDir::new("wasm-exports");
    let source = repo_root().join("tests/compiler/native/wasm/exports.jai");
    let module = dir.join("exports.wasm");
    let args = [
        source.to_str().unwrap(),
        "-target",
        "wasm64-unknown-unknown",
        "-O2",
        "-exe",
        module.to_str().unwrap(),
    ];

    if jaic(&dir, &args).is_none() {
        return;
    }

    let module = dir.join("exports.wasm");
    let imports = imports(&module);

    assert!(
        imports.contains(&"env.host_report".to_string()),
        "{imports:?}"
    );
    assert!(
        imports.contains(&"host_graphics.draw".to_string()),
        "{imports:?}"
    );
    assert!(
        !imports.iter().any(|i| i.starts_with("wasi")),
        "{imports:?}"
    );
    let output = node()
        .unwrap()
        .arg(repo_root().join("tests/compiler/native/wasm/exports.mjs"))
        .arg(&module)
        .output()
        .unwrap();
    let stdout = text(&output.stdout);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(
        stdout.contains("report triangle 5050\ntriangle 5050\n"),
        "{stdout}"
    );
    assert!(stdout.ends_with("count_bits 11\n"), "{stdout}");
}

/// jaifmt compiled to WebAssembly formats every golden case exactly as expected
/// (`tools/browser/check_jaifmt_wasm.ts`, which CI also runs against native jaifmt).
#[test]
fn jaifmt_wasm_formats_the_golden_cases() {
    let dir = TempDir::new("wasm-jaifmt");
    let source = repo_root().join("jaifmt/wasm.jai");
    let module = dir.join("jaifmt.wasm");
    let args = [
        source.to_str().unwrap(),
        "-os",
        "wasm",
        "-O2",
        "-no_debug_info",
        "-exe",
        module.to_str().unwrap(),
    ];

    if jaic(&dir, &args).is_none() {
        return;
    }

    let output = node()
        .unwrap()
        .arg(repo_root().join("tools/browser/check_jaifmt_wasm.ts"))
        .arg("wasi")
        .arg(dir.join("jaifmt.wasm"))
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}{}",
        text(&output.stdout),
        text(&output.stderr)
    );
    let piped = wasi_run(&dir.join("jaifmt.wasm"), &[], "f :: ()\n{\n  x:=1;\n}\n");

    assert_eq!(text(&piped.stdout), "f :: () {\n    x := 1;\n}\n");
    assert_eq!(piped.status.code(), Some(0));
}

/// `jaic jaifmt/build.jai - wasm` builds the same WASI module through the Compiler module.
#[test]
fn jaifmt_wasm_from_the_build_metaprogram() {
    let dir = TempDir::new("wasm-jaifmt-metaprogram");
    let build = repo_root().join("jaifmt/build.jai");
    let module = dir.join("jaifmt.wasm");
    let args = [
        build.to_str().unwrap(),
        "-",
        "wasm",
        "-o",
        module.to_str().unwrap(),
    ];

    if jaic(&dir, &args).is_none() {
        return;
    }

    let piped = wasi_run(&module, &[], "f :: ()\n{\n  x:=1;\n}\n");

    assert_eq!(text(&piped.stdout), "f :: () {\n    x := 1;\n}\n");
    assert_eq!(piped.status.code(), Some(0));
}

/// Every corpus case the interpreter passes behaves the same as a WASI module.
#[test]
fn corpus_runs_as_wasm_like_the_interpreter() {
    let dir = TempDir::new("wasm-corpus");
    let (mut checked, mut failures) = (0, Vec::new());

    for case in corpus_cases() {
        let interp = test_support::jaic!()
            .arg("-interp")
            .arg(&case.source)
            .current_dir(case.source.parent().unwrap())
            .output()
            .unwrap();

        if !matches(&case, &interp) {
            continue;
        }

        let module = dir.join(format!("{}.wasm", case.id));
        let args = [
            case.source.to_str().unwrap(),
            "-os",
            "wasm",
            "-exe",
            module.to_str().unwrap(),
        ];
        let Some(_) = jaic(case.source.parent().unwrap(), &args) else {
            return;
        };

        checked += 1;
        let output = wasi_run(&module, &[], "");

        if !matches(&case, &output) {
            failures.push(format!(
                "{}: wasm exit {:?}, stdout {:?}, stderr {:?} (expected exit {}, stdout {:?})",
                case.id,
                output.status.code(),
                text(&output.stdout),
                text(&output.stderr),
                case.exit_code,
                case.stdout
            ));
        }
    }

    assert!(checked > 0, "no corpus case passes under the interpreter");
    assert!(
        failures.is_empty(),
        "{} of {checked} cases differ as wasm:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// `s128`, `u128` and `float128` arithmetic on wasm, whose toolchain has none of the 128-bit
/// routines: `Runtime_Support`'s do the work, and agree with the folded constants.
#[test]
fn wasm_wide_scalars_agree_with_folded_constants() {
    let dir = TempDir::new("wasm-wide-scalars");
    let program = super::wide_scalars::wide_scalars_program(&dir);

    for flag in ["-O0", "-O2"] {
        let module = dir.join(format!("wide{flag}.wasm"));
        let args = [
            program.to_str().unwrap(),
            "-os",
            "wasm",
            flag,
            "-exe",
            module.to_str().unwrap(),
        ];

        if jaic(&dir, &args).is_none() {
            return;
        }

        let output = wasi_run(&module, &[], "");

        assert_eq!(
            output.status.code(),
            Some(0),
            "{flag}: {}",
            text(&output.stderr)
        );
    }
}

/// A library beside its module links when the program calls a function that another of the library's objects calls
/// too: both sides name the import module `env`, which wasm-ld needs before it has read the definition.
#[test]
fn a_wasm_program_shares_a_function_with_the_library_it_links() {
    for (cpu, triple) in [
        ("wasm32", "wasm32-unknown-wasi"),
        ("wasm64", "wasm64-unknown-wasi"),
    ] {
        let dir = TempDir::new("wasm-shared-function");
        let (first, last) = (dir.join("first.c"), dir.join("last.c"));

        std::fs::write(
            &first,
            "int last(void);\nint first(void) { return last() + 1; }\n",
        )
        .unwrap();
        std::fs::write(&last, "int last(void) { return 41; }\n").unwrap();

        if !c_archive(&dir, &[&first, &last], &[], "pair", cpu) {
            return;
        }

        std::fs::rename(
            dir.join(format!("out/native-libs/wasm-{cpu}/libpair.a")),
            dir.join("libpair.a"),
        )
        .unwrap();

        let program = dir.join("shared.jai");

        std::fs::write(
            &program,
            "#import \"Basic\";\npair :: #library \"libpair\";\nfirst :: () -> s32 #foreign pair;\n\
             last :: () -> s32 #foreign pair;\nmain :: () { print(\"% %\\n\", first(), last()); }\n",
        )
        .unwrap();

        let Some(module) = build_with_archives(&dir, &program, triple) else {
            return;
        };
        let run = wasi_run(&module, &[], "");

        assert!(run.status.success(), "{triple}: {}", text(&run.stderr));
        assert_eq!(text(&run.stdout), "42 41\n", "{triple}");
    }
}

/// C code that uses setjmp and longjmp runs in a wasm program at either memory width when it is
/// compiled with the exception-handling flags `build_native_libs.py` pins for wasm and linked
/// with `tools/native_libs/wasm/sjlj.c`: `tests/compiler/native/wasm/c_jumps.c` checks jumps
/// down a deep call chain, past another function's env and back to the same env.
#[test]
fn c_code_in_a_wasm_program_can_longjmp() {
    let root = repo_root();
    let checks = root.join("tests/compiler/native/wasm/c_jumps.c");
    let support = root.join("tools/native_libs/wasm/sjlj.c");
    let flags = [
        "-mexception-handling",
        "-mllvm",
        "-wasm-enable-sjlj",
        "-mllvm",
        "-wasm-use-legacy-eh=true",
    ];

    for (cpu, triple) in [
        ("wasm32", "wasm32-unknown-wasi"),
        ("wasm64", "wasm64-unknown-wasi"),
    ] {
        let dir = TempDir::new("wasm-c-jumps");

        if !c_archive(&dir, &[&checks, &support], &flags, "c_jumps", cpu) {
            return;
        }

        let Some(module) = build_with_archives(
            &dir,
            &root.join("tests/compiler/native/wasm/c_jumps.jai"),
            triple,
        ) else {
            return;
        };
        let run = wasi_run(&module, &[], "");

        assert!(run.status.success(), "{triple}: {}", text(&run.stderr));
        assert_eq!(text(&run.stdout), "all passed\n", "{triple}");
    }
}

/// A library jacket builds from source has no host import to fall back on: the link fails and says
/// so, where it used to write a module that no page or WASI runtime could load. A host import of the
/// program's own still links.
#[test]
fn a_library_without_a_wasm_build_fails_the_link() {
    if node().is_none() || !toolchain::buildable("wasm64-unknown-unknown") {
        return;
    }

    let dir = TempDir::new("wasm-missing-library");

    std::fs::write(
        dir.path().join("image.jai"),
        "stb :: #import \"stb_image\";\nmain :: () { stb.stbi_image_free(null); }\n",
    )
    .unwrap();

    let output = test_support::jaic!()
        .args(["image.jai", "-os", "wasm"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let stderr = text(&output.stderr);

    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains("`stb_image` has no WebAssembly build"),
        "{stderr}"
    );
    assert!(!dir.path().join("image.wasm").exists(), "{stderr}");

    std::fs::write(
        dir.path().join("host.jai"),
        "page :: #system_library \"page\";\nbeep :: () #c_call #foreign page;\nmain :: () { beep(); }\n",
    )
    .unwrap();
    jaic(dir.path(), &["host.jai", "-os", "wasm"]).unwrap();

    assert!(imports(&dir.path().join("host.wasm")).contains(&"page.beep".to_string()));
}

/// A build for wasm runs a thunk for the address, inside the default of `Context` itself.
#[test]
fn wasm_builds_a_context_default_that_is_the_address_of_a_variable() {
    let dir = TempDir::new("wasm-context-pointer");
    let name = "add-context-pointer-to-global.jai";

    std::fs::copy(
        repo_root().join("tests/compiler/regressions").join(name),
        dir.join(name),
    )
    .unwrap();
    jaic(&dir, &[name, "-os", "wasm", "-backend", "llvm"]);
}
