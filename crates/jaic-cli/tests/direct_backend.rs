//! Ours: `-backend direct` is by name only, and a build it cannot write fails naming what it
//! refuses; it never falls back to another code generator.
use test_support::TempDir;

const JAIC: &str = env!("CARGO_BIN_EXE_jaic");

const HELLO: &str = "#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n";

/// 32-bit x86 has no lowering: the build fails naming the target, and nothing else writes it.
/// (What a lowering refuses inside a function names the function too: `jaic-direct`'s tests.)
#[test]
fn a_target_without_a_lowering_fails_by_name() {
    let dir = TempDir::new("direct-backend-hello");
    let source = dir.write("hello.jai", HELLO);
    let exe = dir.path().join("hello");
    let out = std::process::Command::new(JAIC)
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
    let out = std::process::Command::new(JAIC)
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
    let out = std::process::Command::new(JAIC)
        .args(["-backend", "nope", "-quiet"])
        .output()
        .expect("jaic runs");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        stderr.contains("llvm, cranelift, tpde or direct"),
        "{stderr}"
    );
}
