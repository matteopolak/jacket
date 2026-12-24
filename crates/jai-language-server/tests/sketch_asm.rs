//! What `#asm` may do in the compile-time code the editor sketches.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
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
