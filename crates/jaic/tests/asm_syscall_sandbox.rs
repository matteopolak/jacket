//! A sandboxed host makes only the system calls that map or release memory: compile-time code
//! that runs `syscall` gets `-1` for any other.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

const SOURCE: &str = r#"
#import "Basic";
raw :: (number: s64, a1: s64, a2: s64, a3: s64, a4: s64, a5: s64, a6: s64) -> s64 {
    result: s64 = ---;
    #asm SYSCALL_SYSRET {
        mov.q call: gpr === a, number;
        mov.q r1:   gpr === di, a1;
        mov.q r2:   gpr === si, a2;
        mov.q r3:   gpr === d, a3;
        mov.q r4:   gpr === 10, a4;
        mov.q r5:   gpr === 8, a5;
        mov.q r6:   gpr === 9, a6;
        syscall t1:, t2:, call, r1, r2, r3, r4, r5, r6;
        mov result, call;
    }
    return result;
}
#run {
    // mmap(null, 4096, READ|WRITE, PRIVATE|ANONYMOUS, -1, 0)
    address := raw(9, 0, 4096, 3, 0x22, -1, 0);
    page := cast(*s64) address;
    page.* = 42;
    assert(page.* == 42);
    assert(raw(11, address, 4096, 0, 0, 0, 0) == 0);
    // getpid is not a memory call.
    assert(raw(39, 0, 0, 0, 0, 0, 0) == -1);
}
main :: () {}
"#;

#[test]
fn a_sandboxed_run_maps_memory_and_nothing_else() {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, Arc::new(NativeFs));

    compiler
        .ct
        .interp
        .set_host(Box::new(jaic::interp::SandboxHost::default()));

    if let Err(error) = compiler.compile_sources(&[ProgramSource::String(SOURCE.into())]) {
        panic!("{}", error.render(&compiler.src.sources));
    }
}
