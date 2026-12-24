//! C ABI layouts, by-value structs, callbacks and sanitized builds.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

use super::{JAIC, abi_layout, build_and_run, build_and_run_with, exe_path, jaic, repo_root};

fn abi_manifest(target: &str) -> abi_layout::Manifest {
    let text =
        std::fs::read_to_string(repo_root().join("tests/compiler/abi/manifest.txt")).unwrap();
    abi_layout::parse(&text, target).unwrap_or_else(|e| panic!("{e}"))
}

/// The stdlib's hand-written C declarations (`tests/compiler/abi/manifest.txt`) against the host's own
/// headers: sizes, alignments, field offsets, integer signedness and constants. Every CI host
/// runs this, so a layout copied from another CPU or OS fails on the host it is wrong for.
#[test]
fn stdlib_c_abi_matches_host_headers() {
    let os = match std::env::consts::OS {
        "linux" => "linux",
        "macos" => "macos",
        "windows" => "windows",
        other => panic!(
            "the stdlib ABI manifest has sections for linux, macos and windows only, not {other}"
        ),
    };
    let cpu = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    let target = format!("{os}-{cpu}");
    let dir = TempDir::new("native-abi-layout");

    if toolchain::host_cc().is_none() {
        return;
    }

    let mismatches = abi_layout::check_host(JAIC, &abi_manifest(&target), &target, &dir)
        .unwrap_or_else(|e| panic!("{e}"));

    assert!(
        mismatches.is_empty(),
        "{} stdlib declarations differ from the C headers:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

/// The same check for targets this host cannot run, from `JAIC_ABI_CROSS` (`;`-separated
/// `os-cpu[:clang args]`, e.g. `macos-x64;windows-x64`); clang must have that target's headers.
/// CI sets it on the macOS legs (`macos-x64`, whose headers come with the SDK). Skipped, with a
/// note, when the variable is unset or empty.
#[test]
fn stdlib_c_abi_matches_cross_target_headers() {
    let specs = jacket_config::env::ABI_CROSS.get().unwrap_or_default();

    if specs.trim().is_empty() {
        toolchain::skip("JAIC_ABI_CROSS names no target to check");
        return;
    }

    let clang = jacket_config::env::ABI_CLANG
        .get()
        .unwrap_or_else(|| "clang".into());
    let mut failures = Vec::new();

    for spec in specs.split(';').filter(|s| !s.trim().is_empty()) {
        let target = abi_layout::cross_target(spec.trim()).unwrap_or_else(|e| panic!("{e}"));
        let dir = TempDir::new(&target.name);

        match abi_layout::check_cross(JAIC, &clang, &abi_manifest(&target.name), &target, &dir) {
            Ok(mismatches) => failures.extend(mismatches),
            Err(e) => failures.push(format!("[{}] {e}", target.name)),
        }
    }

    assert!(
        failures.is_empty(),
        "{} problems:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// C structs by value across the C ABI: foreign calls from the interpreter and from native code, and
/// native `#c_call` definitions called back from C. Skipped when no C compiler is installed.
#[test]
fn c_structs_by_value() {
    let fixture = repo_root().join("tests/compiler/native/c-structs-by-value");
    let dir = TempDir::new("native-c-structs");

    for name in [
        "structs.c",
        "types.jai",
        "foreign_calls.jai",
        "callbacks.jai",
    ] {
        std::fs::copy(fixture.join(name), dir.join(name)).unwrap();
    }

    let lib = if cfg!(target_os = "macos") {
        "libstructs.dylib"
    } else {
        "libstructs.so"
    };
    // Windows: a static `libstructs.lib` from Clang for the native build; the interpreter is
    // checked against a DLL below.
    let mut steps = vec![Command::new(
        toolchain::host_cc().expect("a C compiler is installed"),
    )];

    if cfg!(windows) {
        steps[0].args(["-c", "structs.c", "-o", "structs.o"]);
        let mut archive = toolchain::command("llvm-ar");

        archive.args(["rcs", "libstructs.lib", "structs.o"]);
        steps.push(archive);
    } else {
        steps[0].args(["-shared", "-fPIC", "-o", lib, "structs.c"]);
    }

    if cfg!(target_os = "macos") {
        // Found through the executable's rpath rather than relative to the working directory.
        steps[0].arg("-Wl,-install_name,@rpath/libstructs.dylib");
    }

    for step in &mut steps {
        let Ok(output) = step.current_dir(&dir).output() else {
            test_support::toolchain::unavailable(
                "no C compiler",
                "install `cc` (Debian: `apt install clang`)",
            );
            return;
        };

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let calls = "{11, 22} {2, 4, 6} {5, 6, 7, 8} 10 {-7, 9} {99, 2.5} {11, 22, 33} {11, 22}\n832\n8940414\n";
    let callbacks = "{111, 47} {10, 20, 30, 40} {8, 4}\n832\n{12, 10.25} {7.5, 5.25}\n8940414\n";
    let run_interp = |name: &str| {
        let output = jaic!()
            .args(["-interp", &format!("{name}.jai")])
            .current_dir(&dir)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    };

    if !cfg!(windows) {
        assert_eq!(run_interp("foreign_calls"), calls);
        assert_eq!(run_interp("callbacks"), callbacks);
    }

    let run_native = |name: &str| {
        let output = llvm_run(&dir.join(format!("{name}.jai")), &dir, name).unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
    };

    assert_eq!(run_native("foreign_calls"), calls);
    assert_eq!(run_native("callbacks"), callbacks);
    direct_runs(&dir, &[("foreign_calls", calls), ("callbacks", callbacks)]);

    // Windows: the interpreter loads the fixture as `libstructs.dll` (built after the native
    // runs, since its import library replaces the static `libstructs.lib`). An MSVC DLL exports
    // only what it is told to, so every function defined in `structs.c` is named. On x64 the
    // callbacks go through the Microsoft x64 thunks (`callbacks/win64.rs`).
    if cfg!(windows) {
        let source = std::fs::read_to_string(dir.join("structs.c")).unwrap();
        let mut link = toolchain::command("clang");

        link.args(["-shared", "structs.c", "-o", "libstructs.dll"]);

        for line in source.lines() {
            let starts_definition = line.chars().next().is_some_and(|c| c.is_ascii_alphabetic());

            if !starts_definition || line.starts_with("typedef") {
                continue;
            }

            let Some(head) = line.split('(').next() else {
                continue;
            };

            if let Some(name) = head.split_whitespace().last() {
                link.arg(format!("-Wl,/EXPORT:{}", name.trim_start_matches('*')));
            }
        }

        let output = link.current_dir(&dir).output().unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(run_interp("foreign_calls"), calls);
        assert_eq!(run_interp("callbacks"), callbacks);
    }
}

/// `#c_call` procedures C reads from memory instead of its arguments (a struct field, a global, a
/// `qsort` comparator in a struct), called by C on the interpreter's thread and on threads C
/// starts, and called back through the stored pointer by Jai code. `jaic -interp` gives such
/// procedures native thunk addresses (`crates/jaic/src/interp/mod.rs`). Skipped when no C compiler
/// is installed.
#[test]
fn c_call_procedures_stored_in_memory() {
    let fixture = repo_root().join("tests/compiler/native/c-call-stored");
    let dir = TempDir::new("native-c-call-stored");

    for name in ["stored.c", "stored.jai"] {
        std::fs::copy(fixture.join(name), dir.join(name)).unwrap();
    }

    let compile = |args: &[&str]| {
        let mut cc = Command::new(toolchain::host_cc().expect("a C compiler is installed"));

        cc.args(args).current_dir(&dir);
        let output = cc
            .output()
            .expect("native callback regressions require a C compiler");

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };

    if cfg!(target_os = "macos") {
        compile(&[
            "-shared",
            "-o",
            "libstored.dylib",
            "stored.c",
            "-Wl,-install_name,@rpath/libstored.dylib",
        ]);
    } else if cfg!(windows) {
        // One DLL (and its import library) serves both the interpreter and the native build.
        compile(&["-shared", "stored.c", "-o", "libstored.dll"]);
    } else {
        compile(&[
            "-shared",
            "-fPIC",
            "-pthread",
            "-o",
            "libstored.so",
            "stored.c",
        ]);
    }

    let expected = "115 1006 -9\n21 -4 true true\n[9, 7, 5, 3, 1]\n133\n7 1018 8\n";
    let output = jaic!()
        .args(["-interp", "stored.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    let output = llvm_run(&dir.join("stored.jai"), &dir, "stored").unwrap();

    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    direct_runs(&dir, &[("stored", expected)]);
}

/// Procedure values of either convention passed between a program and a library built by jaic:
/// scalars, aggregates, several results, the context, and calls on the library's threads. The two
/// are built by different backends (LLVM with the direct backend, either way round),
/// and `jaic -interp` calls each build of the library. A procedure the interpreter cannot run for
/// native code is named, where it is passed or called.
#[test]
fn jai_procedures_cross_a_library_boundary() {
    let fixture = repo_root().join("tests/compiler/native/jai-callbacks");
    let dir = TempDir::new("native-jai-callbacks");

    for name in [
        "shared.jai",
        "plugin.jai",
        "host.jai",
        "uncallable_argument.jai",
        "uncallable_stored.jai",
    ] {
        std::fs::copy(fixture.join(name), dir.join(name)).unwrap();
    }

    let lib = if cfg!(target_os = "macos") {
        "libplugin.dylib"
    } else if cfg!(windows) {
        "libplugin.dll"
    } else {
        "libplugin.so"
    };
    let run = |args: &[&str]| jaic!().args(args).current_dir(&dir).output().unwrap();
    let succeeded = |args: &[&str]| {
        let output = run(args);

        assert!(
            output.status.success(),
            "{args:?}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let exe = exe_path(&dir, "host");
    let mut expected = None;

    for (library, program) in [("direct", "llvm"), ("llvm", "direct")] {
        succeeded(&["-shared", "-backend", library, "plugin.jai", "-exe", lib]);
        succeeded(&[
            "host.jai",
            "-backend",
            program,
            "-exe",
            exe.to_str().unwrap(),
        ]);
        let native = Command::new(&exe).current_dir(&dir).output().unwrap();
        let native = String::from_utf8(native.stdout).unwrap();
        let expected = expected.get_or_insert_with(|| native.clone());

        assert_eq!(&native, expected, "{library} library, {program} program");
        assert_eq!(
            &succeeded(&["-interp", "host.jai"]),
            expected,
            "interpreted, {library} library"
        );
    }

    let expected = expected.unwrap();

    // Each part calls every procedure of a table, so all of them print the same results.
    for part in [
        "the library calls the program\n",
        "the program calls the library\n",
        "a thread of the library calls the program\n",
        "three floats 11 12 13\n",
        "context tag 41\n",
        "notified 99\necho true 4 1\n",
    ] {
        assert!(expected.contains(part), "{part:?} not in\n{expected}");
    }

    // `long double` is wider than `float64` on these hosts only.
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        for program in ["uncallable_argument.jai", "uncallable_stored.jai"] {
            let output = run(&["-interp", program]);
            let stderr = String::from_utf8_lossy(&output.stderr);

            assert_eq!(String::from_utf8_lossy(&output.stdout), "before\n");
            assert!(
                stderr.contains("`takes_long_double`: a procedure passing a long double"),
                "{stderr}"
            );
        }
    }
}

/// A `#c_call` procedure that a thread C started calls may block on Jai threads under `jaic -interp`
/// (a mutex, a condition variable, a join, a sleep), callbacks nest in C calls on every kind of
/// thread, and a Jai thread keeps running while another one waits in a long C call; the output
/// matches the native build (`crates/jaic/src/interp/mod.rs`). Deadlocks among Jai threads,
/// and between a C thread's callback and a Jai thread, are reported. Skipped when no C compiler
/// is installed.
#[test]
fn c_thread_callbacks_block_on_jai_threads() {
    let fixture = repo_root().join("tests/compiler/native/c-callback-threads");
    let dir = TempDir::new("native-c-callback-threads");

    for name in ["blocking.c", "blocking.jai", "deadlock.jai"] {
        std::fs::copy(fixture.join(name), dir.join(name)).unwrap();
    }

    let compile = |args: &[&str]| {
        let mut cc = Command::new(toolchain::host_cc().expect("a C compiler is installed"));

        cc.args(args).current_dir(&dir);
        let output = cc
            .output()
            .expect("native callback regressions require a C compiler");

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };

    if cfg!(target_os = "macos") {
        compile(&[
            "-shared",
            "-o",
            "libblocking.dylib",
            "blocking.c",
            "-Wl,-install_name,@rpath/libblocking.dylib",
        ]);
    } else if cfg!(windows) {
        compile(&["-shared", "blocking.c", "-o", "libblocking.dll"]);
    } else {
        compile(&[
            "-shared",
            "-fPIC",
            "-pthread",
            "-o",
            "libblocking.so",
            "blocking.c",
        ]);
    }

    let expected = "mutex: 42\ncondition: 42\njoin: 42\nsleep: 10\nnested: 61\n\
                    nested on a thread of C: 61\nnested on a Jai thread: 31\n\
                    progress while a thread waits in C: 5000050000 1\n";
    let output = jaic!()
        .args(["-interp", "blocking.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "jaic -interp blocking.jai exited with {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).replace('\r', ""),
        expected
    );
    let output = llvm_run(&dir.join("blocking.jai"), &dir, "blocking").unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout).replace('\r', ""),
        expected
    );
    direct_runs(&dir, &[("blocking", expected)]);
    // Only a thunk C may hold delays the report by the scheduler's grace period: the thunk
    // `Thread` starts its threads through is run by the scheduler, not C. The program says when
    // it starts (on stderr), so the compile time, long and noisy on a loaded host, is not part
    // of the wait that is measured.
    let grace = jaic::interp::DEADLOCK_GRACE;
    let report = |args: &[&str]| {
        use std::io::{BufRead, BufReader, Read};
        let mut child = jaic!()
            .args(args)
            .current_dir(&dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let out = std::thread::spawn(move || {
            let mut bytes = Vec::new();

            stdout.read_to_end(&mut bytes).ok();
            bytes
        });
        let stderr = BufReader::new(child.stderr.take().unwrap());
        let errors = std::thread::spawn(move || {
            let mut started = None;
            let mut text = String::new();

            for line in stderr.lines() {
                let line = line.unwrap();

                if line.trim_end() == "started" && started.is_none() {
                    started = Some(std::time::Instant::now());
                } else {
                    text.push_str(&line);
                    text.push('\n');
                }
            }

            (started, text)
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let (status, timed_out) = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break (status, false);
            }

            if std::time::Instant::now() >= deadline {
                child.kill().unwrap();
                break (child.wait().unwrap(), true);
            }

            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        let (started, text) = errors.join().unwrap();

        assert!(!timed_out, "{args:?}: deadlock report timed out: {text}");
        let took = started
            .unwrap_or_else(|| panic!("{args:?} never started: {text}"))
            .elapsed();

        assert!(!status.success(), "{args:?} did not fail");
        assert!(
            text.contains("deadlock: every thread is blocked"),
            "{args:?} ({status}): {text}"
        );
        assert!(out.join().unwrap().is_empty(), "{args:?}");
        took
    };
    let jai_only = report(&["-interp", "deadlock.jai"]);
    let callback = report(&["-interp", "deadlock.jai", "--", "callback"]);

    assert!(callback >= grace, "the callback case took {callback:?}");
    assert!(
        jai_only < grace,
        "the Jai-only case took {jai_only:?}, the callback case {callback:?}"
    );
}

/// A `#c_call` procedure called from the top of a stack under `jaic -interp`: its thunk reads only
/// the stack arguments the signature has, so it does not fault on the unmapped page just above
/// (a thread C starts calls its callback from about there). Unix only: the C side switches
/// stacks with `ucontext`.
#[cfg(unix)]
#[test]
fn c_callbacks_from_the_top_of_a_stack() {
    let fixture = repo_root().join("tests/compiler/native/c-callback-threads");
    let dir = TempDir::new("native-c-callback-stack-top");

    for name in ["stack_top.c", "stack_top.jai"] {
        std::fs::copy(fixture.join(name), dir.join(name)).unwrap();
    }

    let library = if cfg!(target_os = "macos") {
        "libstack_top.dylib"
    } else {
        "libstack_top.so"
    };
    let mut cc = toolchain::command("cc");

    cc.args([
        "-shared",
        "-fPIC",
        "-Wno-deprecated-declarations",
        "-o",
        library,
        "stack_top.c",
    ])
    .current_dir(&dir);

    if cfg!(target_os = "macos") {
        cc.arg("-Wl,-install_name,@rpath/libstack_top.dylib");
    }

    let output = cc
        .output()
        .expect("native callback regressions require a C compiler");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = jaic!()
        .args(["-interp", "stack_top.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "jaic -interp stack_top.jai exited with {}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "from the stack top: 42\n"
    );
}

/// More `#c_call` procedures than the interpreter has entry points built in (4096): C reaches each
/// one, those past them through entry points made at run time.
#[test]
fn every_one_of_thousands_of_callbacks_is_the_one_c_calls() {
    use std::fmt::Write as _;

    const COUNT: usize = 4200;

    let dir = TempDir::new("native-many-callbacks");
    let mut source = String::from(
        "#import \"Basic\";\n\
         libc :: #system_library \"libc\";\n\
         Compare :: #type (a: *void, b: *void) -> s32 #c_call;\n\
         qsort :: (base: *void, count: u64, size: u64, compare: Compare) #foreign libc;\n\
         called: s64;\n",
    );

    for i in 0..COUNT {
        writeln!(
            source,
            "f{i} :: (a: *void, b: *void) -> s32 #c_call {{ called = {i}; return 0; }}"
        )
        .unwrap();
    }

    let names: Vec<String> = (0..COUNT).map(|i| format!("f{i}")).collect();

    write!(
        source,
        "all :: Compare.[{}];\n\
         main :: () {{\n\
             pair := s64.[1, 2];\n\
             for f, i: all {{\n\
                 called = -1;\n\
                 qsort(pair.data, 2, 8, f);\n\
                 assert(called == i, \"% ran for %\", called, i);\n\
             }}\n\
             print(\"%\\n\", all.count);\n\
         }}\n",
        names.join(", ")
    )
    .unwrap();
    std::fs::write(dir.join("many.jai"), source).unwrap();

    let output = jaic!()
        .args(["-interp", "many.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("{COUNT}\n"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The interpreter's crash report on Windows (its vectored exception handler; see
/// `crash_in_native_code_names_the_foreign_call` in diagnostics.rs for Unix). It is here because
/// this suite is the one that runs on native Windows hosts. A crash on a thread C started is
/// not blamed on the foreign call the interpreter is making meanwhile.
#[cfg(windows)]
#[test]
fn crash_in_native_code_is_reported_on_windows() {
    let dir = TempDir::new("native-crash-windows");
    let run = |name: &str, source: &str| {
        std::fs::write(dir.join(name), source).unwrap();
        jaic!()
            .args(["-interp", name])
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    // A library name the interpreter resolves to the C runtime DLL.
    let runtime = jaic::c_runtime::Toolchain::interpreter().runtime_names[0].name;
    let output = run(
        "crash.jai",
        &format!(
            "crt :: #system_library \"{runtime}\";\nstrlen :: (s: *u8) -> u64 #foreign crt;\nmeasure :: (p: *u8) -> u64 {{\n    return strlen(p);\n}}\nmain :: () {{\n    n := measure(cast(*u8) 16);\n}}\n"
        ),
    );
    let err = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(121), "{err}");
    assert!(
        err.contains("crash.jai:4:5: error: native code crashed (access violation at address 0x10) while calling foreign procedure `strlen`"),
        "{err}"
    );
    assert!(err.contains("    `measure` at crash.jai:4"), "{err}");

    let output = run(
        "thread.jai",
        "kernel32 :: #system_library \"kernel32\";\nCreateThread :: (attributes: *void, stack: u64, start: *void, parameter: *void, flags: u32, id: *u32) -> *void #foreign kernel32;\nWaitForSingleObject :: (handle: *void, milliseconds: u32) -> u32 #foreign kernel32;\nmain :: () {\n    thread := CreateThread(null, 0, cast(*void) 16, null, 0, null);\n    WaitForSingleObject(thread, 0xffff_ffff);\n}\n",
    );
    let err = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success(), "{err}");
    assert_ne!(output.status.code(), Some(121), "{err}");
    assert!(!err.contains("native code crashed"), "{err}");
}

/// `-sanitize address` reports a use after free with the Jai source line, `-sanitize undefined`
/// an out-of-bounds stack access, and a correct program runs cleanly under both. Not supported
/// on Windows.
#[test]
fn sanitized_builds_report_memory_errors() {
    if cfg!(windows) {
        return;
    }

    let dir = TempDir::new("native-sanitizers");

    std::fs::write(
        dir.join("errors.jai"),
        "#import \"Basic\";\n\
         main :: () {\n\
             args := get_command_line_arguments();\n\
             a := NewArray(4, int);\n\
             a[1] = 5;\n\
             print(\"%\\n\", a[1]);\n\
             if args.count == 2 && args[1] == \"heap\" {\n\
                 array_free(a);\n\
                 print(\"%\\n\", a[2]);\n\
             }\n\
             local: [4] int;\n\
             p := local.data;\n\
             if args.count == 2 && args[1] == \"stack\" p[args.count + 2] = 1;\n\
             print(\"%\\n\", local[0]);\n\
         }\n",
    )
    .unwrap();
    let build = |name: &str, sanitize: &str| {
        let exe = exe_path(&dir, name);
        let output = jaic!()
            .args(["-backend", "llvm"])
            .args(["errors.jai", "-sanitize", sanitize, "-exe"])
            .arg(&exe)
            .current_dir(&dir)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        exe
    };
    let run = |exe: &Path, arg: &str| {
        Command::new(exe)
            .arg(arg)
            .env("ASAN_OPTIONS", "detect_leaks=0")
            .output()
            .unwrap()
    };
    let both = build("both", "address,undefined");
    let clean = run(&both, "none");

    assert_eq!(String::from_utf8_lossy(&clean.stdout), "5\n0\n");
    assert!(clean.status.success());

    let asan = build("asan", "address");
    let heap = run(&asan, "heap");
    let report = String::from_utf8_lossy(&heap.stderr);

    assert!(!heap.status.success());
    assert!(
        report.contains("AddressSanitizer: heap-use-after-free") && report.contains("errors.jai:9"),
        "{report}"
    );

    let ubsan = build("ubsan", "undefined");
    let stack = run(&ubsan, "stack");
    let report = String::from_utf8_lossy(&stack.stderr);

    assert!(!stack.status.success());
    assert!(
        report.contains("errors.jai:13") && report.contains("runtime error: access out of bounds"),
        "{report}"
    );

    let cross = jaic!()
        .args(["-backend", "llvm"])
        .args(["errors.jai", "-sanitize", "address", "-os", "windows"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(!cross.status.success());
    assert!(String::from_utf8_lossy(&cross.stderr).contains("cross builds"));

    // `-coverage` is refused by its own name, not only as a sanitizer.
    let cross = jaic!()
        .args(["errors.jai", "-coverage", "-os", "windows"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&cross.stderr);

    assert!(!cross.status.success());
    assert!(stderr.contains("-coverage"), "{stderr}");
}

/// `-sanitize address,fuzzer` links libFuzzer's engine after the program's objects, so that a
/// GNU-style linker takes the driver the program calls (`LLVMFuzzerRunDriver`) from the archive,
/// and the program runs a case under the engine. Not supported on Windows.
#[test]
fn fuzzer_engine_runs_a_case_of_the_program() {
    if cfg!(windows) {
        return;
    }

    let dir = TempDir::new("native-fuzzer-engine");

    std::fs::write(
        dir.join("engine.jai"),
        "#import \"Basic\";\n\
         #import \"Extensions/Fuzz\";\n\
         ran: s64;\n\
         touch :: (r: *Rng) { ran += 1; }\n\
         main :: () {\n\
             cases := Case.[.{ name = \"touch\", run = touch }];\n\
             exit(run_engine(cases));\n\
         }\n",
    )
    .unwrap();
    let exe = exe_path(&dir, "engine");
    let built = jaic!()
        .args(["-backend", "llvm"])
        .args(["engine.jai", "-sanitize", "address,fuzzer", "-exe"])
        .arg(&exe)
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let run = Command::new(&exe)
        .args(["-runs=20", "-max_len=16"])
        .env("ASAN_OPTIONS", "detect_leaks=0")
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&run.stderr);

    assert!(run.status.success(), "{stderr}");
    assert!(stderr.contains("Done 20 runs"), "{stderr}");
}

/// Each engine input has temporary storage, emptied after it: without it `talloc` falls back to
/// the heap, which nothing frees, and a long run dies out of memory between inputs.
#[test]
fn fuzzer_engine_inputs_have_temporary_storage() {
    if cfg!(windows) {
        return;
    }

    let dir = TempDir::new("native-fuzzer-temp");

    std::fs::write(
        dir.join("engine.jai"),
        "#import \"Basic\";\n\
         #import \"Extensions/Fuzz\";\n\
         touch :: (r: *Rng) {\n\
             assert(context.temporary_storage != null, \"an input without temporary storage\");\n\
             assert(context.temporary_storage.total_bytes_occupied == 0, \"storage of the input before\");\n\
             talloc(4096);\n\
         }\n\
         main :: () {\n\
             cases := Case.[.{ name = \"touch\", run = touch }];\n\
             tprint(\"main's own\");\n\
             exit(run_engine(cases));\n\
         }\n",
    )
    .unwrap();
    let exe = exe_path(&dir, "engine");
    let built = jaic!()
        .args(["-backend", "llvm"])
        .args(["engine.jai", "-sanitize", "address,fuzzer", "-exe"])
        .arg(&exe)
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let run = Command::new(&exe)
        .args(["-runs=20", "-max_len=16"])
        .env("ASAN_OPTIONS", "detect_leaks=0")
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&run.stderr);
    let stdout = String::from_utf8_lossy(&run.stdout);

    assert!(run.status.success(), "{stdout}{stderr}");
    assert!(stderr.contains("Done 20 runs"), "{stderr}");
}

/// An engine run with no cases says so and exits, instead of picking a case from an empty table
/// (a division by zero that libFuzzer reports as "fuzz target exited").
#[test]
fn fuzzer_engine_without_cases_refuses_to_run() {
    if cfg!(windows) {
        return;
    }

    let dir = TempDir::new("native-fuzzer-no-cases");

    std::fs::write(
        dir.join("engine.jai"),
        "#import \"Basic\";\n\
         #import \"Extensions/Fuzz\";\n\
         main :: () {\n\
             cases: [] Case;\n\
             exit(run_engine(cases));\n\
         }\n",
    )
    .unwrap();
    let exe = exe_path(&dir, "engine");
    let built = jaic!()
        .args(["-backend", "llvm"])
        .args(["engine.jai", "-sanitize", "address,fuzzer", "-exe"])
        .arg(&exe)
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let run = Command::new(&exe)
        .args(["-runs=5"])
        .env("ASAN_OPTIONS", "detect_leaks=0")
        .current_dir(&dir)
        .output()
        .unwrap();

    assert_eq!(run.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&run.stdout).contains("no cases to fuzz"),
        "{}",
        String::from_utf8_lossy(&run.stdout)
    );
}

/// `#cpp_return_type_is_non_pod`: a C++ class with a copy constructor or destructor comes back
/// through the hidden result pointer even when it would fit in registers. Compiled code used to
/// expect it in registers, so the callee wrote through whatever the result register held (found
/// by the sanitizer sweep). Skipped without a C++ compiler; not run on Windows.
#[test]
fn cpp_non_pod_results_use_the_hidden_pointer() {
    if cfg!(windows) {
        return;
    }

    let dir = TempDir::new("native-cpp-non-pod");

    std::fs::write(
        dir.join("counter.cpp"),
        "struct Counter {\n\
             int value;\n\
             Counter(int v) : value(v) {}\n\
             Counter(const Counter &o) : value(o.value) {}\n\
             ~Counter() {}\n\
         };\n\
         extern \"C\" Counter make_counter(int v) { return Counter(v * 2 + 1); }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("non_pod.jai"),
        "#import \"Basic\";\n\
         counter :: #library \"libcounter\";\n\
         Counter :: struct { value: s32; }\n\
         make_counter :: (v: s32) -> Counter #foreign counter #cpp_return_type_is_non_pod;\n\
         main :: () { c := make_counter(20); print(\"%\\n\", c.value); }\n",
    )
    .unwrap();
    let lib = if cfg!(target_os = "macos") {
        "libcounter.dylib"
    } else {
        "libcounter.so"
    };
    let mut compile = Command::new("c++");

    compile.args([
        "-shared",
        "-fPIC",
        "-Wno-return-type-c-linkage",
        "-o",
        lib,
        "counter.cpp",
    ]);

    if cfg!(target_os = "macos") {
        compile.arg("-Wl,-install_name,@rpath/libcounter.dylib");
    }

    let Ok(output) = compile.current_dir(&dir).output() else {
        test_support::toolchain::unavailable(
            "no C++ compiler",
            "install `c++` (Debian: `apt install clang`)",
        );
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let interp = jaic!()
        .args(["-interp", "non_pod.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert_eq!(String::from_utf8_lossy(&interp.stdout), "41\n");
    let native = llvm_run(&dir.join("non_pod.jai"), &dir, "non_pod").unwrap();

    assert_eq!(
        String::from_utf8_lossy(&native.stdout),
        "41\n",
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    direct_runs(&dir, &[("non_pod", "41\n")]);
}

/// `#cpp_return_type_is_non_pod` on a `#c_call` procedure C++ calls through a function pointer: the
/// result goes through the hidden pointer (`x8` on `AArch64`) whatever its size, in the interpreter's
/// callback thunks (`AArch64` used to refuse them) and in native builds. Skipped without a C++
/// compiler; not run on Windows.
#[test]
fn cpp_non_pod_callback_results() {
    if cfg!(windows) {
        return;
    }

    let dir = TempDir::new("native-cpp-non-pod-callbacks");

    std::fs::write(
        dir.join("counter.cpp"),
        "struct Counter {\n\
             int value;\n\
             Counter(int v) : value(v) {}\n\
             Counter(const Counter &o) : value(o.value) {}\n\
             ~Counter() {}\n\
         };\n\
         struct Wide {\n\
             long long a, b, c;\n\
             Wide(long long v) : a(v), b(v + 1), c(v + 2) {}\n\
             Wide(const Wide &o) : a(o.a), b(o.b), c(o.c) {}\n\
             ~Wide() {}\n\
         };\n\
         extern \"C\" int run_counter(Counter (*cb)(int), int v) { Counter c = cb(v); return c.value; }\n\
         extern \"C\" long long run_wide(Wide (*cb)(long long), long long v) {\n\
             Wide w = cb(v);\n\
             return w.a * 100 + w.b * 10 + w.c;\n\
         }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("non_pod_callbacks.jai"),
        "#import \"Basic\";\n\
         counter :: #library \"libcounter\";\n\
         Counter :: struct { value: s32; }\n\
         Wide :: struct { a, b, c: s64; }\n\
         run_counter :: (cb: (v: s32) -> Counter #c_call #cpp_return_type_is_non_pod, v: s32) -> s32 #foreign counter;\n\
         run_wide :: (cb: (v: s64) -> Wide #c_call #cpp_return_type_is_non_pod, v: s64) -> s64 #foreign counter;\n\
         make_counter :: (v: s32) -> Counter #c_call #cpp_return_type_is_non_pod {\n\
             c: Counter;\n\
             c.value = v * 2 + 1;\n\
             return c;\n\
         }\n\
         make_wide :: (v: s64) -> Wide #c_call #cpp_return_type_is_non_pod {\n\
             w: Wide;\n\
             w.a = v;\n\
             w.b = v + 1;\n\
             w.c = v + 2;\n\
             return w;\n\
         }\n\
         main :: () { print(\"% %\\n\", run_counter(make_counter, 20), run_wide(make_wide, 1)); }\n",
    )
    .unwrap();
    let lib = if cfg!(target_os = "macos") {
        "libcounter.dylib"
    } else {
        "libcounter.so"
    };
    let mut compile = Command::new("c++");

    compile.args([
        "-shared",
        "-fPIC",
        "-Wno-return-type-c-linkage",
        "-o",
        lib,
        "counter.cpp",
    ]);

    if cfg!(target_os = "macos") {
        compile.arg("-Wl,-install_name,@rpath/libcounter.dylib");
    }

    let Ok(output) = compile.current_dir(&dir).output() else {
        test_support::toolchain::unavailable(
            "no C++ compiler",
            "install `c++` (Debian: `apt install clang`)",
        );
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let interp = jaic!()
        .args(["-interp", "non_pod_callbacks.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert_eq!(
        String::from_utf8_lossy(&interp.stdout),
        "41 123\n",
        "{}",
        String::from_utf8_lossy(&interp.stderr)
    );
    let native = llvm_run(
        &dir.join("non_pod_callbacks.jai"),
        &dir,
        "non_pod_callbacks",
    )
    .unwrap();

    assert_eq!(
        String::from_utf8_lossy(&native.stdout),
        "41 123\n",
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    direct_runs(&dir, &[("non_pod_callbacks", "41 123\n")]);
}

/// C `long double` (`#jaic_type long_double`) across the C ABI: arguments, results and struct
/// members through `#foreign` in the interpreter and natively. On Apple arm64 hosts that can run
/// x86-64 code (Rosetta), the fixture is also built for x86_64-apple-darwin, where long double is
/// the 80-bit x87 format, and the interpreter's soft-float arithmetic is compared bit for bit with
/// the hardware's. Variadic `long double` arguments (`ld_vsum`, `ld_vmix`) ride the same checks. Skipped when no C compiler is installed; not run on Windows.
#[test]
fn c_long_double() {
    if cfg!(windows) {
        return;
    }

    let fixture = repo_root().join("tests/compiler/native/c-long-double");
    let dir = TempDir::new("native-c-long-double");

    for name in [
        "longdouble.c",
        "longdouble.h",
        "types.jai",
        "foreign_calls.jai",
        "callbacks.jai",
        "precision.jai",
        "libm-foreign.jai",
    ] {
        std::fs::copy(fixture.join(name), dir.join(name)).unwrap();
    }

    let lib = if cfg!(target_os = "macos") {
        "liblongdouble.dylib"
    } else {
        "liblongdouble.so"
    };
    let compile = |extra: &[&str]| {
        let mut cc = toolchain::command("cc");

        cc.args(extra)
            .args(["-shared", "-fPIC", "-o", lib, "longdouble.c"]);

        if cfg!(target_os = "macos") {
            cc.arg("-Wl,-install_name,@rpath/liblongdouble.dylib");
        }

        cc.current_dir(&dir).output()
    };
    let Ok(output) = compile(&[]) else {
        test_support::toolchain::unavailable(
            "no C compiler",
            "install `cc` (Debian: `apt install clang`)",
        );
        return;
    };

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let calls = "third 0.333333 wide true\nadd true mix 10.5\nto_double true\nbox 6 tagged 6 true pair true 1\nspill 46.25\nvsum true true\nvmix true 4\n";
    let callbacks = "apply 7.5 true\nbox_apply 4.5\n";
    let jaic = |args: &[&str]| {
        let output = jaic!().args(args).current_dir(&dir).output().unwrap();

        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    };

    assert_eq!(jaic(&["-interp", "foreign_calls.jai"]), calls);
    assert_eq!(jaic(&["-interp", "libm-foreign.jai"]), "ok\n");

    // C calling a Jai procedure that takes a wide long double needs a native build; where long
    // double is float64 the interpreter's callbacks work as usual.
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        assert_eq!(jaic(&["-interp", "callbacks.jai"]), callbacks);
    }

    let run_native = |name: &str| {
        let output = llvm_run(&dir.join(format!("{name}.jai")), &dir, name).unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
    };

    assert_eq!(run_native("libm-foreign"), "ok\n");
    assert_eq!(run_native("foreign_calls"), calls);
    assert_eq!(run_native("callbacks"), callbacks);
    direct_runs(
        &dir,
        &[
            ("libm-foreign", "ok\n"),
            ("foreign_calls", calls),
            ("callbacks", callbacks),
        ],
    );

    // x86-64 under Rosetta: hardware x87 against the interpreter's soft-float.
    let rosetta = cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && Command::new("arch")
            .args(["-x86_64", "/usr/bin/true"])
            .status()
            .is_ok_and(|s| s.success());

    if !rosetta {
        return;
    }

    let output = compile(&["-arch", "x86_64"]).unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let x86 = |name: &str| {
        jaic(&[
            &format!("{name}.jai"),
            "-target",
            "x86_64-apple-darwin",
            "-exe",
            name,
        ]);
        let output = Command::new("arch")
            .args(["-x86_64", &format!("./{name}")])
            .current_dir(&dir)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    };

    assert_eq!(x86("foreign_calls"), calls);
    assert_eq!(x86("callbacks"), callbacks);
    let soft = jaic(&["-interp", "precision.jai", "-target", "x86_64-apple-darwin"]);
    let hard = x86("precision");

    assert!(soft.len() > 10_000, "{soft}");
    assert!(soft == hard, "soft-float x87 differs from the hardware");
}

/// [`build_and_run`] with LLVM, which no longer writes unoptimized builds unless it is named.
pub(super) fn llvm_run(
    source: &Path,
    dir: &Path,
    name: &str,
) -> Result<std::process::Output, String> {
    build_and_run_with(source, dir, name, &["-backend", "llvm"])
}

/// Build each `(name, expected)` program in `dir` with our own code generator and check what it prints (`crates/jaic-direct/src/lib.rs`).
pub(super) fn direct_runs(dir: &Path, programs: &[(&str, &str)]) {
    for &(name, expected) in programs {
        let source = dir.join(format!("{name}.jai"));
        let output = build_and_run_with(
            &source,
            dir,
            &format!("{name}-direct"),
            &["-backend", "direct"],
        )
        .unwrap();

        assert_eq!(
            String::from_utf8_lossy(&output.stdout).replace('\r', ""),
            expected,
            "{name} with direct: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// C variadic foreign calls in a native build (Apple arm64 passes variadic arguments on the stack).
#[test]
fn c_variadic_calls() {
    let dir = TempDir::new("native-varargs");
    let source = repo_root().join("tests/compiler/regressions/c-variadic-foreign-calls.jai");
    let output = build_and_run(&source, &dir, "varargs").unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "ok\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Our own code generator (crates/jaic-direct/src/lib.rs).
    let output =
        build_and_run_with(&source, &dir, "varargs-direct", &["-backend", "direct"]).unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout).replace('\r', ""),
        "ok\n",
        "with direct"
    );
}
