//! Ours: a build `-backend direct` cannot write fails naming what it refuses and how many
//! functions it declines; where `direct` is only the default (unoptimized wasm, and
//! `-unoptimized_backend direct`), LLVM writes such a build instead.
use test_support::TempDir;

const HELLO: &str = "#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n";

/// 32-bit x86 has no lowering: the build fails naming the target, and nothing else writes it.
/// (What a lowering refuses inside a function names the function too: `jaic-direct`'s tests.)
#[test]
fn a_target_without_a_lowering_fails_by_name() {
    let dir = TempDir::new("direct-backend-hello");
    let source = dir.write("hello.jai", HELLO);
    let exe = dir.path().join("hello");
    let out = test_support::jaic!()
        .args([
            "-backend",
            "direct",
            "-target",
            "i686-linux-gnu",
            "-quiet",
            "-exe",
        ])
        .arg(&exe)
        .arg(&source)
        .output()
        .expect("jaic runs");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(!out.status.success(), "{stderr}");
    assert!(
        stderr.contains("direct does not support the X86 Linux target"),
        "{stderr}"
    );
    assert!(
        !exe.exists(),
        "no fallback code generator wrote the program"
    );
}

/// `@Module_Asm` text is assembled by LLVM's assembler, as `-backend llvm` does, into an object
/// of its own next to direct's: the program calls the procedure it defines.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn module_assembly_links_beside_the_direct_objects() {
    let dir = TempDir::new("direct-backend-module-asm");
    let source = dir.write(
        "main.jai",
        "add_seven_text :: \".text\\n.globl add_seven\\nadd_seven:\\n    leaq 7(%rdi), %rax\\n    ret\\n\"; @Module_Asm\n\
         add_seven :: (x: s64) -> s64 #elsewhere #c_call;\n\
         #import \"Basic\";\n\
         main :: () { print(\"%\\n\", add_seven(35)); }\n",
    );
    let exe = dir.path().join("main");
    let out = test_support::jaic!()
        .env("JAIC_PROGRESS", "plain")
        .args(["-backend", "direct", "-exe"])
        .arg(&exe)
        .arg(&source)
        .output()
        .expect("jaic runs");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "{stderr}");
    assert!(
        test_support::status::backend(&stderr).as_deref() == Some("direct"),
        "{stderr}"
    );

    let run = std::process::Command::new(&exe)
        .output()
        .expect("the program runs");

    assert_eq!(String::from_utf8_lossy(&run.stdout), "42\n");
    assert!(
        !dir.path().join("main.scratch").exists(),
        "the object writer's scratch folder is removed"
    );
}

#[test]
fn the_usage_error_names_direct() {
    let out = test_support::jaic!()
        .args(["-backend", "nope", "-quiet"])
        .output()
        .expect("jaic runs");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(stderr.contains("llvm or direct"), "{stderr}");
}

/// A shared object direct writes links: its `.eh_frame` names each function by its section and
/// offset, not by a global symbol another module may preempt, which `ld` refuses without PIC
/// (`R_X86_64_PC32 against symbol ... can not be used when making a shared object`).
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn a_shared_object_with_an_exported_function_links() {
    let dir = TempDir::new("direct-backend-shared");
    let source = dir.write(
        "lib.jai",
        "#program_export\nexported :: () -> s32 #no_context { return 42; }\nmain :: () {}\n",
    );
    let library = dir.path().join("made.so");
    let out = test_support::jaic!()
        .args(["-backend", "direct", "-shared", "-quiet", "-exe"])
        .arg(&library)
        .arg(&source)
        .output()
        .expect("jaic runs");

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(&std::fs::read(&library).unwrap()[..4], b"\x7fELF");
}

/// A build direct cannot write names the first function it declines and counts them all.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn a_declined_build_counts_the_functions() {
    let dir = TempDir::new("direct-backend-declined");
    let declined = |name: &str| {
        format!("#program_export \"{name}\"\n{name} :: () #c_call {{\n    pause();\n}}\n")
    };
    let source = dir.write(
        "two.jai",
        format!(
            "pause :: () #intrinsic \"llvm.x86.sse2.pause\";\n{}{}main :: () {{}}\n",
            declined("first"),
            declined("second")
        ),
    );
    let out = test_support::jaic!()
        .args([
            "-backend",
            "direct",
            "-target",
            "aarch64-unknown-linux-gnu",
            "-quiet",
            "-exe",
        ])
        .arg(dir.path().join("two"))
        .arg(&source)
        .output()
        .expect("jaic runs");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(!out.status.success(), "{stderr}");
    assert!(
        stderr.contains("in 'first' (2 functions declined in all)"),
        "{stderr}"
    );
}

/// `-unoptimized_backend direct` makes direct the default of unoptimized builds: they are direct's,
/// and a build that asks for optimization is LLVM's, as with direct as the default.
#[test]
fn direct_as_the_unoptimized_backend_leaves_optimized_builds_to_llvm() {
    let dir = TempDir::new("direct-backend-unoptimized");
    let source = dir.write("hello.jai", HELLO);

    for (args, backend) in [(&[][..], "direct"), (&["-o"][..], "llvm")] {
        let exe = dir.path().join("hello");
        let out = test_support::jaic!()
            .env("JAIC_PROGRESS", "plain")
            .args(["-unoptimized_backend", "direct"])
            .args(args)
            .arg("-exe")
            .arg(&exe)
            .arg(&source)
            .output()
            .expect("jaic runs");
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert!(out.status.success(), "{args:?}: {stderr}");
        let line = test_support::status::backend(&stderr)
            .unwrap_or_else(|| panic!("{args:?}: no backend: {stderr}"));

        assert!(line.starts_with(backend), "{args:?}: {line}");

        let ran = std::process::Command::new(&exe).output().expect("it runs");

        assert_eq!(String::from_utf8_lossy(&ran.stdout), "hello\n", "{args:?}");
    }
}

/// What `jaic` prints as the backend of a build of `source` into `dir` with `args`, direct being
/// the default of unoptimized builds (`-unoptimized_backend direct`). The build must succeed.
fn backend_of(dir: &TempDir, source: &std::path::Path, args: &[&str]) -> String {
    let out = test_support::jaic!()
        .env("JAIC_PROGRESS", "plain")
        .args(["-unoptimized_backend", "direct"])
        .args(args)
        .arg("-exe")
        .arg(dir.path().join("out"))
        .arg(source)
        .output()
        .expect("jaic runs");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "{args:?}: {stderr}");
    test_support::status::backend(&stderr)
        .unwrap_or_else(|| panic!("{args:?}: no backend: {stderr}"))
}

/// Asserts that LLVM wrote a build direct refused, and that the backend line says why.
fn assert_fell_back(line: &str, why: &str) {
    assert!(line.starts_with("llvm "), "{line}");
    assert!(
        line.contains("(fallback: direct does not support ") && line.contains(why),
        "{line}"
    );
}

/// A target direct has no lowering for is LLVM's when direct is only the default. The object
/// needs no linker or C library of the target.
#[test]
fn as_the_default_a_target_without_a_lowering_falls_back_to_llvm() {
    let dir = TempDir::new("direct-fallback-target");
    let source = dir.write(
        "o.jai",
        "#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n\
         #run { b :: #import \"Compiler\"; o := b.get_build_options(); o.output_type = .OBJECT_FILE; b.set_build_options(o); }\n",
    );

    let line = backend_of(&dir, &source, &["-target", "i686-linux-gnu"]);

    assert_fell_back(&line, "the X86 Linux target");
}

/// An option direct cannot honour sends the build to LLVM when direct is only the default, and
/// the program's module assembly still goes with it.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn as_the_default_a_refused_option_falls_back_to_llvm() {
    let dir = TempDir::new("direct-fallback-option");
    let source = dir.write(
        "main.jai",
        "add_seven_text :: \".text\\n.globl add_seven\\nadd_seven:\\n    leaq 7(%rdi), %rax\\n    ret\\n\"; @Module_Asm\n\
         add_seven :: (x: s64) -> s64 #elsewhere #c_call;\n\
         #import \"Basic\";\n\
         main :: () { print(\"%\\n\", add_seven(35)); }\n",
    );

    for (args, why) in [
        (&["-sanitize", "address"][..], "sanitizers and coverage"),
        (&["-coverage"][..], "sanitizers and coverage"),
    ] {
        assert_fell_back(&backend_of(&dir, &source, args), why);

        let ran = std::process::Command::new(dir.path().join("out"))
            // A `-coverage` program writes its data file where it runs.
            .current_dir(dir.path())
            .output()
            .expect("the program runs");

        assert_eq!(String::from_utf8_lossy(&ran.stdout), "42\n", "{args:?}");
    }
}

/// A function direct declines sends the whole build to LLVM when direct is only the default: an
/// arm64 barrier is an `llvm.*` procedure only LLVM compiles.
#[test]
fn as_the_default_a_declined_function_falls_back_to_llvm() {
    let dir = TempDir::new("direct-fallback-function");
    let source = dir.write(
        "one.jai",
        "barrier :: (domain: s32) #intrinsic \"llvm.aarch64.dmb\";\n\
         #program_export\n\
         fence :: () #c_call { barrier(11); }\n\
         main :: () {}\n\
         #run { b :: #import \"Compiler\"; o := b.get_build_options(); o.output_type = .OBJECT_FILE; b.set_build_options(o); }\n",
    );
    let line = backend_of(&dir, &source, &["-target", "aarch64-unknown-linux-gnu"]);

    assert_fell_back(&line, "in 'fence'");
}

/// Android on arm64, the main Android CPU, is direct's to write: an ELF object for `aarch64`, with
/// no NDK needed to make it. (`corpus_runs_natively_for_arm64_android_with_direct` runs programs.)
#[test]
// The bytes of an ELF header, not a program's data.
#[allow(clippy::disallowed_methods)]
fn arm64_android_objects_are_direct_objects() {
    let dir = TempDir::new("direct-backend-arm64-android");
    let source = dir.write(
        "o.jai",
        "#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n\
         #run { b :: #import \"Compiler\"; o := b.get_build_options(); o.output_type = .OBJECT_FILE; b.set_build_options(o); }\n",
    );
    let object = dir.path().join("out.o");
    let out = test_support::jaic!()
        .args([
            "-backend",
            "direct",
            "-target",
            "aarch64-linux-android",
            "-quiet",
            "-exe",
        ])
        .arg(&object)
        .arg(&source)
        .output()
        .expect("jaic runs");

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let bytes = std::fs::read(&object).expect("the object");

    // `\x7fELF`, then `e_machine` 183 (AArch64) at offset 18.
    assert_eq!(&bytes[..4], b"\x7fELF");
    assert_eq!(u16::from_le_bytes([bytes[18], bytes[19]]), 183);
}

/// An x86-64 object built by a program whose metaprogram runs `set` on its `Build_Options`.
fn option_program(set: &str) -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new("direct-fallback-build-option");
    let source = dir.write(
        "o.jai",
        format!(
            "#import \"Basic\";\nmain :: () {{ print(\"hello\\n\"); }}\n\
             #run {{ b :: #import \"Compiler\"; o := b.get_build_options(); \
             o.output_type = .OBJECT_FILE; {set} b.set_build_options(o); }}\n"
        ),
    );

    (dir, source)
}

const LINUX: [&str; 2] = ["-target", "x86_64-unknown-linux-gnu"];

/// Each of these asks for something only LLVM does; direct once built the program and left it out
/// without a word.
#[test]
fn as_the_default_a_build_option_direct_cannot_honour_falls_back_to_llvm() {
    for (set, why, written) in [
        ("o.llvm_options.output_llvm_ir = true;", "LLVM", Some("ll")),
        ("o.llvm_options.output_bitcode = true;", "LLVM", Some("bc")),
        (
            "o.llvm_options.output_bitcode_before_optimizations = true;",
            "LLVM",
            Some("bc"),
        ),
        ("o.enable_frame_pointers = false;", "frame pointers", None),
        (
            "o.llvm_options.machine_code_optimization_setting = .AGGRESSIVE;",
            "machine code optimization",
            None,
        ),
    ] {
        let (dir, source) = option_program(set);

        assert_fell_back(&backend_of(&dir, &source, &LINUX), why);

        if let Some(extension) = written {
            assert!(
                std::fs::read_dir(dir.path())
                    .expect("the build folder")
                    .flatten()
                    .any(|e| e.path().extension().is_some_and(|x| x == extension)),
                "{set}: no .{extension} file"
            );
        }
    }

    let (dir, source) = option_program("");
    let args = [LINUX[0], LINUX[1], "-dev_o0_passes", "default<O0>"];

    assert_fell_back(&backend_of(&dir, &source, &args), "LLVM pass");
}

/// Options that ask for nothing direct's code does not already do leave the build with direct:
/// it never uses the red zone, always keeps frame pointers, and has no optimization pipeline for
/// the pipeline's switches to change.
#[test]
fn as_the_default_a_build_option_direct_honours_stays_direct() {
    let (dir, source) = option_program(
        "o.disable_redzone = true; o.enable_frame_pointers = true; \
         o.llvm_options.machine_code_optimization_setting = .NONE; \
         o.llvm_options.enable_tail_calls = false; o.llvm_options.disable_inlining = true;",
    );
    let line = backend_of(&dir, &source, &LINUX);

    assert_eq!(line, "direct");
}

/// An unoptimized wasm build that names no code generator is direct's; `-backend llvm` and an
/// optimized build are LLVM's, and what direct cannot write goes to LLVM with its reason.
#[test]
fn wasm_is_directs_unless_named_or_optimized() {
    if !["wasm32-unknown-wasi", "wasm64-unknown-wasi"]
        .into_iter()
        .all(test_support::toolchain::buildable)
    {
        return;
    }

    let dir = TempDir::new("direct-wasm-default");
    let source = dir.write("hello.jai", HELLO);
    let backend = |args: &[&str]| {
        let out = test_support::command::jaic_unflagged(env!("CARGO_BIN_EXE_jaic"))
            .env("JAIC_PROGRESS", "plain")
            .args(args)
            .arg("-exe")
            .arg(dir.path().join("out.wasm"))
            .arg(&source)
            .output()
            .expect("jaic runs");
        let stderr = String::from_utf8_lossy(&out.stderr);

        assert!(out.status.success(), "{args:?}: {stderr}");
        test_support::status::backend(&stderr)
            .unwrap_or_else(|| panic!("{args:?}: no backend: {stderr}"))
    };

    for target in [
        "wasm32-unknown-wasi",
        "wasm64-unknown-wasi",
        "wasm32-unknown-web",
    ] {
        assert_eq!(backend(&["-target", target]), "direct", "{target}");

        for args in [&["-backend", "llvm"][..], &["-O1"]] {
            let line = backend(&[&["-target", target][..], args].concat());

            assert!(
                line.starts_with("llvm ") && !line.contains("fallback"),
                "{target} {args:?}: {line}"
            );
        }
    }

    let ir = dir.path().join("out.ll").display().to_string();
    let refused = backend(&["-target", "wasm32-unknown-wasi", "-emit_ir", &ir]);

    assert_fell_back(&refused, "-emit_ir");
}

/// Every parameter of a procedure is in a wasm build's debug information: those passed by
/// reference (a string, a struct, an array) as much as those passed by value.
#[test]
fn wasm_debug_information_describes_every_parameter() {
    if !["wasm32-unknown-wasi", "wasm64-unknown-wasi"]
        .into_iter()
        .all(test_support::toolchain::buildable)
    {
        return;
    }

    let dir = TempDir::new("direct-wasm-parameters");
    let source = dir.write(
        "p.jai",
        "#import \"Basic\";\n\
         Big :: struct { a, b, c: int; }\n\
         take :: (name: string, big: Big, n: int, pair: [2] int) -> int {\n\
             return name.count + big.a + n + pair[1];\n\
         }\n\
         main :: () { print(\"%\\n\", take(\"hi\", .{1, 2, 3}, 4, .[5, 6])); }\n",
    );
    let dwarfdump = test_support::toolchain::llvm_tool("llvm-dwarfdump")
        .unwrap_or_else(|missing| panic!("{missing}"));

    for target in ["wasm32-unknown-wasi", "wasm64-unknown-wasi"] {
        let module = dir.path().join("p.wasm");

        test_support::process::checked(
            test_support::jaic!()
                .args(["-backend", "direct", "-quiet", "-target", target, "-exe"])
                .arg(&module)
                .arg(&source),
        );

        let dump = test_support::process::checked(
            std::process::Command::new(&dwarfdump)
                .args(["--name=take", "--show-children"])
                .arg(&module),
        );
        let parameters: Vec<&str> = dump
            .split("DW_TAG_")
            .filter(|die| die.starts_with("formal_parameter"))
            .filter_map(|die| die.split("DW_AT_name\t(\"").nth(1)?.split('"').next())
            .collect();

        assert_eq!(parameters, ["name", "big", "n", "pair"], "{target}: {dump}");
    }
}

/// A wasm shift by a constant needs no guard against amounts past the width, and a local read
/// right after it is written is a `local.tee`.
#[test]
fn wasm_constant_shifts_and_reread_locals_are_short() {
    if !test_support::toolchain::buildable("wasm32-unknown-wasi") {
        return;
    }

    let dir = TempDir::new("direct-wasm-size");
    let source = dir.write(
        "s.jai",
        "#import \"Basic\";\n\
         shifts :: (x: u32, y: s32, z: u8) -> u64 {\n\
             a := (x << 5) + (x >> 7) + cast,no_check(u32) (y >> 3) + cast(u32) (z << 2) + cast(u32) (z >> 1);\n\
             b := (x << 40) + (x >> 32) + cast,no_check(u32) (y >> 99) + cast(u32) (z >> 8);\n\
             return (cast(u64) a << 32) | b;\n\
         }\n\
         main :: () { print(\"%\\n\", shifts(0x8000_0021, -64, 0xf1)); }\n",
    );
    let objdump = test_support::toolchain::llvm_tool("llvm-objdump")
        .unwrap_or_else(|missing| panic!("{missing}"));
    let module = dir.path().join("s.wasm");
    let build = |backend: &str| {
        test_support::process::checked(
            test_support::jaic!()
                .args([
                    "-backend",
                    backend,
                    "-quiet",
                    "-target",
                    "wasm32-unknown-wasi",
                    "-exe",
                ])
                .arg(&module)
                .arg(&source),
        );
    };

    build("direct");

    let text = test_support::process::checked(
        std::process::Command::new(&objdump)
            .args(["-d", "--no-show-raw-insn"])
            .arg(&module),
    );
    let body: Vec<&str> = text
        .split(">:\n")
        .zip(text.split(">:\n").skip(1))
        .find(|(header, _)| {
            header
                .rsplit('<')
                .next()
                .is_some_and(|n| n.starts_with("shifts."))
        })
        .map_or_else(
            || panic!("no `shifts` in {text}"),
            |(_, body)| {
                body.lines()
                    .filter_map(|l| l.split_once(':'))
                    .map(|(_, i)| i.trim())
                    .collect()
            },
        );

    assert!(!body.iter().any(|i| i.ends_with("select")), "{body:#?}");

    let reread = body.windows(2).find(|w| {
        w[0].strip_prefix("local.set")
            .is_some_and(|local| w[1].strip_prefix("local.get") == Some(local))
    });

    assert_eq!(reread, None, "{body:#?}");

    if let Some(mut node) = test_support::toolchain::node() {
        let ran = test_support::process::checked(
            node.arg(test_support::repo::path("tools/wasi_run.ts"))
                .arg(&module),
        );

        // What LLVM's build of the same program prints.
        build("llvm");

        let want = test_support::process::checked(
            test_support::toolchain::node()
                .expect("found above")
                .arg(test_support::repo::path("tools/wasi_run.ts"))
                .arg(&module),
        );

        assert_eq!(ran, want);
    }
}

/// Dividing by a zero found at run time stops a direct wasm module with the same report and exit
/// code as LLVM's, for each division and width.
#[test]
fn wasm_division_by_zero_is_reported() {
    if !test_support::toolchain::buildable("wasm32-unknown-wasi") {
        return;
    }

    let Some(_) = test_support::toolchain::node() else {
        return;
    };
    let dir = TempDir::new("direct-wasm-zero");
    let module = dir.path().join("z.wasm");

    for (ty, op) in [("s64", "/"), ("u32", "%"), ("s8", "%"), ("u16", "/")] {
        let source = dir.write(
            "z.jai",
            format!(
                "#import \"Basic\";\n\
                 main :: () {{\n\
                     zero: {ty};\n\
                     n: {ty} = 100;\n\
                     print(\"%\\n\", n {op} zero);\n\
                 }}\n"
            ),
        );
        let run = |backend: &str| {
            test_support::process::checked(
                test_support::jaic!()
                    .args([
                        "-backend",
                        backend,
                        "-quiet",
                        "-target",
                        "wasm32-wasi",
                        "-exe",
                    ])
                    .arg(&module)
                    .arg(&source),
            );

            let out = test_support::toolchain::node()
                .expect("found above")
                .args(["--no-warnings"])
                .arg(test_support::repo::path("tools/wasi_run.ts"))
                .arg(&module)
                .output()
                .expect("node runs");

            (
                out.status.code(),
                String::from_utf8_lossy(&out.stderr).into_owned(),
            )
        };
        let want = run("llvm");

        assert!(want.1.contains("integer division by zero"), "{want:?}");
        assert_eq!(run("direct"), want, "{ty} {op}");
    }
}

/// Machine code follows the order blocks run in, so the row that ends a procedure's prologue
/// (where a debugger stops for a breakpoint on its name) is its first statement's, although the
/// stack trace pass appends the entry's blocks after the loops.
#[test]
fn the_prologue_ends_at_the_first_statement() {
    if !cfg!(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )) {
        return;
    }

    let dir = TempDir::new("direct-prologue");
    let source = dir.write(
        "p.jai",
        "#import \"Basic\";\n\
         twice :: (n: int) -> int { return n * 2; }\n\
         work :: (n: int) -> int {\n\
             total := twice(n);\n\
             for row: 0..n {\n\
                 for column: 0..n {\n\
                     total += twice(row) + column;\n\
                 }\n\
             }\n\
             print(\"%\\n\", total);\n\
             return total;\n\
         }\n\
         main :: () { work(4); }\n",
    );
    let exe = dir.path().join("p");
    let dwarfdump = test_support::toolchain::llvm_tool("llvm-dwarfdump")
        .unwrap_or_else(|missing| panic!("{missing}"));

    test_support::process::checked(
        test_support::jaic!()
            .args(["-backend", "direct", "-quiet", "-exe"])
            .arg(&exe)
            .arg(&source),
    );

    let entry = test_support::process::checked(
        std::process::Command::new(&dwarfdump)
            .arg("--name=work")
            .arg(&exe),
    );
    let low = entry
        .split_once("DW_AT_low_pc\t(0x")
        .and_then(|(_, rest)| rest.split_once(')'))
        .and_then(|(hex, _)| u64::from_str_radix(hex, 16).ok())
        .unwrap_or_else(|| panic!("no `work` in {entry}"));
    let table = test_support::process::checked(
        std::process::Command::new(&dwarfdump)
            .arg("--debug-line")
            .arg(&exe),
    );
    let first = table
        .lines()
        .filter(|l| l.contains("prologue_end"))
        .filter_map(|l| {
            let mut columns = l.split_whitespace();
            let address = u64::from_str_radix(columns.next()?.strip_prefix("0x")?, 16).ok()?;

            Some((address, columns.next()?.parse::<u32>().ok()?))
        })
        .filter(|&(address, _)| address >= low)
        .min();

    assert_eq!(first.map(|(_, line)| line), Some(4), "{table}");
}

/// A breakpoint set on a procedure's declaration line has code there: its entry's row.
#[test]
fn the_declaration_line_is_mapped_at_the_entry() {
    if !cfg!(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )) {
        return;
    }

    let dir = TempDir::new("direct-entry-line");
    let source = dir.write(
        "p.jai",
        "#import \"Basic\";\n\
         twice :: (n: int) -> int { return n * 2; }\n\
         work :: (n: int) -> int {\n\
             total := twice(n);\n\
             return total;\n\
         }\n\
         main :: () { print(\"%\\n\", work(4)); }\n",
    );
    let exe = dir.path().join("p");
    let dwarfdump = test_support::toolchain::llvm_tool("llvm-dwarfdump")
        .unwrap_or_else(|missing| panic!("{missing}"));

    test_support::process::checked(
        test_support::jaic!()
            .args(["-backend", "direct", "-quiet", "-exe"])
            .arg(&exe)
            .arg(&source),
    );

    let entry = test_support::process::checked(
        std::process::Command::new(&dwarfdump)
            .arg("--name=work")
            .arg(&exe),
    );
    let low = entry
        .split_once("DW_AT_low_pc\t(0x")
        .and_then(|(_, rest)| rest.split_once(')'))
        .and_then(|(hex, _)| u64::from_str_radix(hex, 16).ok())
        .unwrap_or_else(|| panic!("no `work` in {entry}"));
    let table = test_support::process::checked(
        std::process::Command::new(&dwarfdump)
            .arg("--debug-line")
            .arg(&exe),
    );
    let entry_row = format!("{low:#018x}      3 ");

    assert!(table.lines().any(|l| l.starts_with(&entry_row)), "{table}");
}

/// A fault inside direct (here a file where its object writer keeps a folder) stops the build,
/// though direct is only its default: what fails once code is being made never goes to LLVM.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn a_fault_inside_direct_stops_the_build() {
    let dir = TempDir::new("direct-fault");
    let source = dir.write("hello.jai", HELLO);
    let exe = dir.path().join("hello");

    // The build takes over a scratch folder an earlier one left, and what is in it.
    std::fs::create_dir(dir.path().join("hello.o.tmp")).unwrap();
    dir.write("hello.o.tmp/hello.scratch", "");
    let out = test_support::jaic!()
        .env("JAIC_PROGRESS", "plain")
        .args(["-unoptimized_backend", "direct", "-exe"])
        .arg(&exe)
        .arg(&source)
        .output()
        .expect("jaic runs");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(!out.status.success(), "{stderr}");
    assert!(!stderr.contains("llvm "), "{stderr}");
    assert!(!exe.exists(), "no other code generator wrote the program");
}

/// C structs of binary128 `long double` go in the arm64 vector registers (AAPCS64 HFAs), so direct
/// compiles them everywhere they appear: foreign calls, variadics, `#c_call` procedures C calls,
/// and calls through pointers. The program is built for arm64 and run under qemu against C.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn arm64_passes_binary128_structs_as_c_does() {
    let dir = TempDir::new("direct-arm64-long-double");
    let fixture = test_support::repo::root().join("tests/compiler/native/c-long-double");

    for name in [
        "longdouble.c",
        "longdouble.h",
        "types.jai",
        "foreign_calls.jai",
        "callbacks.jai",
    ] {
        std::fs::copy(fixture.join(name), dir.join(name)).expect("copy the fixture");
    }

    dir.write(
        "pointers.jai",
        "#import \"Basic\";\n\
         longdouble :: #library \"liblongdouble\";\n\
         #load \"types.jai\";\n\
         main :: () {\n\
             third := ld_third();\n\
             swap := pair_swap;\n\
             scale := box_scale;\n\
             pair := swap(.{ 1, third });\n\
             print(\"% % %\\n\", pair.a == third, cast(float64) pair.b, cast(float64) scale(.{ 1.5 }, 4).v);\n\
         }\n",
    );

    const CC: &str = "aarch64-linux-gnu-gcc";
    const HINT: &str = "install them (Debian: `apt install gcc-aarch64-linux-gnu qemu-user`)";
    let compiled = test_support::toolchain::command(CC)
        .args(["-shared", "-fPIC", "-o", "liblongdouble.so", "longdouble.c"])
        .current_dir(&dir)
        .output();

    if !compiled.is_ok_and(|o| o.status.success()) {
        test_support::toolchain::unavailable("no arm64 C compiler", HINT);
        return;
    }

    let calls = "third 0.333333 wide true\nadd true mix 10.5\nto_double true\n\
                 box 6 tagged 6 true pair true 1\nspill 46.25\nvsum true true\nvmix true 4\n";

    for (name, expected) in [
        ("foreign_calls", calls),
        ("callbacks", "apply 7.5 true\nbox_apply 4.5\n"),
        ("pointers", "true 1 6\n"),
    ] {
        let built = test_support::jaic!()
            .args(["-backend", "direct", "-target", "aarch64-unknown-linux-gnu"])
            .args(["-linker", CC, "-exe", name])
            .arg(format!("{name}.jai"))
            .current_dir(&dir)
            .output()
            .expect("jaic runs");

        assert!(
            built.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&built.stderr)
        );

        let ran = test_support::toolchain::command("qemu-aarch64")
            .arg(dir.join(name))
            .env("LD_LIBRARY_PATH", dir.path())
            .env("QEMU_LD_PREFIX", "/usr/aarch64-linux-gnu")
            .output()
            .expect("qemu-aarch64 runs");

        assert_eq!(String::from_utf8_lossy(&ran.stdout), expected, "{name}");
    }
}

/// `-timings_raw` names the functions direct took longest to compile.
#[test]
fn timings_name_the_slowest_functions() {
    let dir = TempDir::new("direct-slow-functions");
    let source = dir.write("hello.jai", HELLO);
    let out = test_support::jaic!()
        .args(["-backend", "direct", "-timings_raw", "-exe"])
        .arg(dir.path().join("hello"))
        .arg(&source)
        .output()
        .expect("jaic runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let listed: Vec<&str> = stderr
        .lines()
        .filter_map(|line| line.strip_prefix("jaic-slow-function: "))
        .collect();

    assert!(out.status.success(), "{stderr}");
    assert_eq!(listed.len(), 5, "{stderr}");
    assert!(
        listed.iter().all(|line| line.split(' ').count() >= 3),
        "{stderr}"
    );
}

/// Direct writes the objects of every target it lowers for from every host: each build here names
/// it, so a refusal fails. The object needs no linker or C library of the target.
#[test]
// The bytes of object file headers, not a program's data.
#[allow(clippy::disallowed_methods)]
fn every_target_is_cross_built_from_this_host() {
    let dir = TempDir::new("direct-backend-cross");
    let source = dir.write(
        "o.jai",
        "#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n\
         #run { b :: #import \"Compiler\"; o := b.get_build_options(); o.output_type = .OBJECT_FILE; b.set_build_options(o); }\n",
    );
    // What the file starts with, and where and what it says its machine is.
    let elf = |machine: u16| (&b"\x7fELF"[..], 18, machine.to_le_bytes().to_vec());
    let coff = |machine: u16| (&b""[..], 0, machine.to_le_bytes().to_vec());
    let mach_o = |cpu: u32| (&b"\xcf\xfa\xed\xfe"[..], 4, cpu.to_le_bytes().to_vec());
    let wasm = || (&b"\0asm"[..], 4, vec![1, 0, 0, 0]);

    for (target, (magic, at, machine)) in [
        ("x86_64-unknown-linux-gnu", elf(62)),
        ("aarch64-unknown-linux-gnu", elf(183)),
        ("x86_64-linux-android", elf(62)),
        ("aarch64-linux-android", elf(183)),
        ("x86_64-pc-windows-msvc", coff(0x8664)),
        ("aarch64-pc-windows-msvc", coff(0xaa64)),
        ("x86_64-apple-darwin", mach_o(0x0100_0007)),
        ("aarch64-apple-darwin", mach_o(0x0100_000c)),
        ("wasm32-unknown-wasi", wasm()),
        ("wasm64-unknown-wasi", wasm()),
    ] {
        let object = dir.path().join(format!("{target}.o"));
        let out = test_support::jaic!()
            .args(["-backend", "direct", "-target", target, "-quiet", "-exe"])
            .arg(&object)
            .arg(&source)
            .output()
            .expect("jaic runs");

        assert!(
            out.status.success(),
            "{target}: {}",
            String::from_utf8_lossy(&out.stderr)
        );

        let bytes = std::fs::read(&object).expect("the object");

        assert!(bytes.starts_with(magic), "{target}");
        assert_eq!(&bytes[at..at + machine.len()], machine, "{target}");
    }

    // What direct refuses goes to LLVM on every host too (these two build for the host only, and
    // neither for Windows).
    if !cfg!(windows) {
        for flags in [&["-sanitize", "address"][..], &["-coverage"][..]] {
            assert_fell_back(&backend_of(&dir, &source, flags), "sanitizers and coverage");
        }
    }
}

/// C gets a by-value argument's copy, or its place on the stack, aligned as far as the type, which
/// direct's frame does not reach past 16.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn as_the_default_an_over_aligned_argument_falls_back_to_llvm() {
    let dir = TempDir::new("direct-fallback-alignment");

    for (name, program) in [
        (
            "fixed.jai",
            "c :: #system_library \"c\";\n\
             take :: (w: Wide) #foreign c \"abs\";\n\
             main :: () { w: Wide; take(w); }\n",
        ),
        (
            "variadic.jai",
            "c :: #system_library \"c\";\n\
             printf :: (format: *u8, args: ..Any) -> s32 #foreign c;\n\
             main :: () { w: Wide; printf(\"\", w); }\n",
        ),
        (
            "callback.jai",
            "take :: (w: Wide) #c_call {}\n\
             main :: () { p := take; w: Wide; p(w); }\n",
        ),
    ] {
        let source = dir.write(
            name,
            format!("Wide :: struct #align 32 {{ a: s64; }}\n{program}"),
        );

        assert_fell_back(
            &backend_of(&dir, &source, &[]),
            "an argument aligned to 32 bytes",
        );
    }
}

/// `-timings_raw` says where direct's code generation went, as it does for the other backends.
#[test]
fn timings_report_directs_stages() {
    let dir = TempDir::new("direct-stages");
    let source = dir.write("hello.jai", HELLO);
    let out = test_support::jaic!()
        .args(["-backend", "direct", "-timings_raw", "-exe"])
        .arg(dir.path().join("hello"))
        .arg(&source)
        .output()
        .expect("jaic runs");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success(), "{stderr}");

    for stage in ["emit", "unit"] {
        assert!(
            stderr.contains(&format!("jaic-codegen-stage: {stage} ")),
            "{stage}: {stderr}"
        );
    }
}

/// `direct` has no module count, so asking for one is an error and not ignored.
/// The CI sweep that divides every build runs the tests of `direct` too.
#[test]
fn a_count_for_llvm_leaves_a_direct_build_alone() {
    let dir = test_support::TempDir::new("direct-llvm-units");

    std::fs::write(dir.join("main.jai"), "main :: () {}\n").unwrap();

    let build = test_support::command::jaic_unflagged(env!("CARGO_BIN_EXE_jaic"))
        .args(["main.jai", "-dev_llvm_units", "4", "-backend", "direct"])
        .arg("-exe")
        .arg(dir.join("main"))
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
}

#[test]
fn codegen_units_need_llvm() {
    let dir = TempDir::new("direct-units");
    let source = dir.write("hello.jai", HELLO);
    let build = |flags: &[&str]| {
        test_support::command::jaic_unflagged(env!("CARGO_BIN_EXE_jaic"))
            .args(["-codegen_units", "3", "-exe"])
            .arg(dir.path().join("hello"))
            .args(flags)
            .arg(&source)
            .output()
            .expect("jaic runs")
    };
    let refused = build(&[]);
    let stderr = String::from_utf8_lossy(&refused.stderr);

    assert!(!refused.status.success(), "{stderr}");
    assert!(
        stderr.contains("`-codegen_units` does not apply to `direct`"),
        "{stderr}"
    );

    for flags in [&["-O2"][..], &["-backend", "llvm"][..]] {
        let built = build(flags);

        assert!(
            built.status.success(),
            "{flags:?}: {}",
            String::from_utf8_lossy(&built.stderr)
        );
    }
}

/// A `-coverage` build goes to LLVM with the IR `-backend llvm` gets: a library's `inline`
/// procedures are still called, so their lines are counted.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn a_coverage_build_keeps_the_calls_llvm_gets() {
    let dir = TempDir::new("direct-fallback-coverage-calls");
    let source = dir.write(
        "main.jai",
        "#import \"Basic\";\n#import \"Math\";\n#import \"Srgb\";\n\
         main :: () { print(\"%\\n\", linear_to_srgb(Vector3.{1, 0, 0}).x); }\n",
    );
    let defined = |name: &str, extra: &[&str]| {
        let ir = dir.path().join(name);
        let path = ir.to_str().expect("a UTF-8 path");

        backend_of(
            &dir,
            &source,
            &[&["-coverage", "-emit_ir", path][..], extra].concat(),
        );

        let text = std::fs::read_to_string(&ir).expect("the IR");

        text.lines().filter(|l| l.starts_with("define ")).count()
    };

    assert_eq!(
        defined("default.ll", &[]),
        defined("llvm.ll", &["-backend", "llvm"])
    );
}

/// `direct` puts all code in the text section, so a procedure with `@Section` is LLVM's to
/// write, and the program has the section it names.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn a_procedure_in_a_named_section_is_not_left_in_text() {
    let dir = TempDir::new("direct-backend-section");
    let source = dir.write(
        "main.jai",
        "placed :: () {} @Section(\"jai_placed\")\nmain :: () { placed(); }\n",
    );

    assert_fell_back(&backend_of(&dir, &source, &[]), "@Section");

    let exe = std::fs::read(dir.path().join("out")).expect("the program was written");

    assert!(exe.windows(10).any(|w| w == b"jai_placed"));
}

/// The frame offsets of `direct` are 32 bits, so a frame of 1 GiB or more is LLVM's to write:
/// one past 2 GiB would move the stack pointer the wrong way.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn a_huge_frame_is_not_wrapped_into_32_bits() {
    let dir = TempDir::new("direct-backend-huge-frame");
    let source = dir.write(
        "main.jai",
        "huge :: (i: s64) -> u8 { a: [3_000_000_000] u8 = ---; a[i] = 7; return a[i]; }\n\
         main :: () { huge(0); }\n",
    );

    assert_fell_back(&backend_of(&dir, &source, &[]), "1 GiB");
}
