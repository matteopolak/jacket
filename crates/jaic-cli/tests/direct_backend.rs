//! Ours: `-backend direct` is by name only, and a build it cannot write fails naming what it
//! refuses and how many functions it declines; it never falls back to another code generator.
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

    assert!(
        stderr.contains("llvm, cranelift, tpde or direct"),
        "{stderr}"
    );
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
    let syscall = |name: &str| {
        format!(
            "#program_export \"{name}\"\n\
             {name} :: (fd: s64, data: *u8, count: s64) -> s64 #c_call {{\n\
                 result: s64 = ---;\n\
                 #asm SYSCALL_SYSRET {{\n\
                     clobber_c: gpr === c;\n\
                     clobber_11: gpr === 11;\n\
                     mov.q number: gpr === a, 1;\n\
                     mov.q third: gpr === d, count;\n\
                     mov.q second: gpr === si, data;\n\
                     mov.q first: gpr === di, fd;\n\
                     syscall clobber_c, clobber_11, number, third, first, second;\n\
                     mov result, number;\n\
                 }}\n\
                 return result;\n\
             }}\n"
        )
    };
    let source = dir.write(
        "two.jai",
        format!(
            "{}{}main :: () {{}}\n",
            syscall("write_one"),
            syscall("write_two")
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
        stderr.contains("in 'write_one' (2 functions declined in all)"),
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
