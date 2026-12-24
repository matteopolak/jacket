//! What `#asm` may do in the compile-time code the editor sketches.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
use jai_language_server::DiagnosticSeverity;
use test_support::lsp::{at, project, session, uri_of};

/// The sketch of a macro nothing expands runs its `#run` code. A `syscall` there does not reach
/// the machine's files, and `cpuid` only describes the processor.
#[test]
fn a_sketch_makes_no_system_call_from_asm() {
    let dir = project("sketch-asm-syscall", &[]);
    let marker = dir.join("created");
    let program = format!(
        "create :: () -> string {{\n    \
         path := \"{}\\0\".data;\n    \
         #asm SYSCALL_SYSRET {{\n        \
         mov.q call: gpr === a, 257;\n        \
         mov.q folder: gpr === di, -100;\n        \
         mov.q name: gpr === si, path;\n        \
         mov.q flags: gpr === d, 65;\n        \
         mov.q mode: gpr === 10, 420;\n        \
         syscall t1:, t2:, call;\n    }}\n    \
         #asm {{ cpuid a:, b:, c:, d:; }}\n    \
         return \"seen := 1;\";\n}}\n\
         arm :: () #expand {{\n    #insert #run create();\n}}\nmain :: () {{\n}}\n",
        marker.display()
    );
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.open(uri.clone(), 1, program.clone()).unwrap();
    assert!(s.hover(&uri, at(&program, "create ::")).unwrap().is_some());
    assert!(!marker.exists());
}

/// `syscall` in an `#asm` block with `number`, `first` and `second` as its arguments.
const CALL: &str = r"
call :: (number: u64, first: u64, second: u64, access: u64 = 0, flags: u64 = 0) -> u64 {
    result: u64;
    #asm SYSCALL_SYSRET {
        mov.q rax: gpr === a, number;
        mov.q rdi: gpr === di, first;
        mov.q rsi: gpr === si, second;
        mov.q rdx: gpr === d, access;
        mov.q r10: gpr === 10, flags;
        mov.q r8: gpr === 8, -1;
        mov.q r9: gpr === 9, 0;
        syscall t1:, t2:, rax;
        mov.q result, rax;
    }
    return result;
}
";

/// Code the editor runs never unmaps memory it did not map itself, sketched or not: the whole
/// address space below the stack is asked for here, the server's own included.
#[test]
fn unmapping_what_was_not_mapped_leaves_the_server_running() {
    let dir = project("sketch-asm-munmap", &[]);
    // `checks` is 15 when each of the four answers is as it should be.
    let program = format!(
        "{CALL}\
         drop :: () -> u64 {{\n    \
         refused := call(11, 0x10000, 0x7000_0000_0000);\n    \
         page := call(9, 0, 4096, 3, 0x22);\n    \
         (cast(*u8) page).* = 1;\n    \
         dropped := call(28, page, 4096, 4);\n    \
         freed := call(11, page, 4096);\n    \
         again := call(11, page, 4096);\n    \
         checks: u64 = 0;\n    \
         if refused == 0xffff_ffff_ffff_ffff  checks += 1;\n    \
         if dropped == 0  checks += 2;\n    \
         if freed == 0  checks += 4;\n    \
         if again == 0xffff_ffff_ffff_ffff  checks += 8;\n    \
         return checks;\n}}\n\
         sketched :: () #expand {{\n    #insert #run tprint(\"n := %;\", drop());\n}}\n\
         #assert #run drop() == 15;\nmain :: () {{\n}}\n"
    );
    let program = format!("#import \"Basic\";\n{program}");
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();

    s.open(uri.clone(), 1, program.clone()).unwrap();
    let found = s.diagnostics(&uri).unwrap();

    assert!(
        found
            .iter()
            .all(|d| d.severity != DiagnosticSeverity::Error),
        "{found:?}"
    );
}
