//! A compile-time program that uses a block after freeing it gets a trap, not freed host memory.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use test_support::compiler::bootstrap;

fn compile(source: &str) -> Result<(), String> {
    let mut options = Options::host();

    options.runtime_support = false;
    options.import_paths.push("/lib".into());
    options.preload = Some("/lib/prelude/module.jai".into());
    let mut fs = VirtualFs::default();

    fs.insert(
        "/lib/prelude/module.jai",
        format!(
            "{} Type_Info_Variant :: struct {{using #as info:Type_Info; name:string; variant_of:*Type_Info; variant_flags:u32;}}",
            bootstrap::BOOTSTRAP
        )
        .as_bytes(),
    );
    let mut c = Compiler::new(options, Arc::new(fs));

    c.ct.interp
        .set_host(Box::new(jaic::interp::SandboxHost::default()));
    c.compile_sources(&[ProgramSource::String(source.into())])
        .map_err(|error| error.render(&c.src.sources))
}

const MALLOC: &str = "libc :: #library,system \"c\";\n\
    malloc :: (size: u64) -> *void #foreign libc;\n\
    free :: (block: *void) #foreign libc;\n";

#[test]
fn a_block_read_or_written_after_it_was_freed_is_a_runtime_trap() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    for access in ["return q.*;", "q.* = 9; return 0;"] {
        let source = format!(
            "{MALLOC}use :: () -> s64 {{ q := cast(*s64) malloc(16); q.* = 5; free(q); {access} }}\n\
             #run use();\nmain :: () {{}}"
        );
        let error = compile(&source).expect_err("the access after free must trap");

        assert!(error.contains("use after free"), "{error}");
    }
}

#[test]
fn a_live_block_and_a_reused_block_are_fine() {
    let source = format!(
        "{MALLOC}use :: () -> s64 {{\n\
            q := cast(*s64) malloc(16); q.* = 5; free(q);\n\
            r := cast(*s64) malloc(16); r.* = 7;\n\
            return r.*;\n\
         }}\n#run use();\nmain :: () {{}}"
    );

    compile(&source).unwrap();
}

/// `malloc` answers a request no heap can hold with null, whatever was freed before.
#[test]
fn a_block_too_big_for_the_heap_is_null() {
    for size in ["0xffff_ffff_ffff_ffd0", "0x7fff_ffff_ffff_ffd0"] {
        let source = format!(
            "{MALLOC}use :: () -> bool {{\n\
                first := malloc(64); q := malloc(64); free(q);\n\
                return malloc({size}) == null;\n\
             }}\n#assert(#run use());\nmain :: () {{}}"
        );

        compile(&source).unwrap();
    }
}

#[test]
fn an_access_past_the_end_of_a_live_block_is_a_runtime_trap() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    for access in ["return q[4];", "q[4] = 9; return 0;"] {
        let source = format!(
            "{MALLOC}use :: () -> s64 {{\n\
                q := cast(*s64) malloc(32); next := cast(*s64) malloc(32);\n\
                q[0] = 5; next[0] = 6;\n\
                {access}\n\
             }}\n#run use();\nmain :: () {{}}"
        );
        let error = compile(&source).expect_err("the access past the block must trap");

        assert!(error.contains("heap buffer overflow"), "{error}");
    }
}

#[test]
fn the_last_element_of_a_block_is_fine() {
    let source = format!(
        "{MALLOC}use :: () -> s64 {{\n\
            q := cast(*s64) malloc(32); q[3] = 5; return q[3];\n\
         }}\n#run use();\nmain :: () {{}}"
    );

    compile(&source).unwrap();
}

const C_STRINGS: &str = "libc :: #library,system \"c\";\n\
    malloc :: (size: u64) -> *void #foreign libc;\n\
    memcpy :: (to: *void, from: *void, n: u64) -> *void #foreign libc;\n\
    memcmp :: (a: *void, b: *void, n: u64) -> s32 #foreign libc;\n\
    strlen :: (s: *u8) -> u64 #foreign libc;\n\
    strcmp :: (a: *u8, b: *u8) -> s32 #foreign libc;\n\
    block :: (fill: u8) -> *u8 {\n\
        p := cast(*u8) malloc(16);\n\
        for 0..15 p[it] = fill;\n\
        return p;\n\
    }\n";

#[test]
fn the_c_string_and_copy_stand_ins_trap_when_they_run_off_the_end_of_a_block() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    for call in [
        "return cast(s64) strlen(block(65));",
        "return cast(s64) strcmp(block(65), block(65));",
        "memcpy(block(1), block(2), 17); return 0;",
        "memcpy(block(1), block(2), 32); return 0;",
        "return cast(s64) memcmp(block(1), block(1), 17);",
    ] {
        let source =
            format!("{C_STRINGS}use :: () -> s64 {{ {call} }}\n#run use();\nmain :: () {{}}");
        let error = compile(&source).expect_err("the call past the block must trap");

        assert!(error.contains("heap buffer overflow"), "{call}: {error}");
    }
}

#[test]
fn the_c_string_and_copy_stand_ins_accept_what_fits_in_a_block() {
    let source = format!(
        "{C_STRINGS}use :: () -> s64 {{\n\
            a := block(65); a[15] = 0; b := block(65); b[15] = 0;\n\
            memcpy(a, b, 16);\n\
            return cast(s64) strlen(a) + cast(s64) strcmp(a, b) + cast(s64) memcmp(a, b, 16);\n\
         }}\n#run use();\nmain :: () {{}}"
    );

    compile(&source).unwrap();
}

/// An access far past every block names the program's address and says that it was a write.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn an_access_far_past_the_heap_names_the_programs_address() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    let source = format!(
        "{MALLOC}use :: (far: s64) {{ q := cast(*u8) malloc(16); q[far] = 9; }}\n\
         #run use(1 << 35);\nmain :: () {{}}"
    );
    let error = compile(&source).expect_err("the access outside the heap must trap");

    assert!(error.contains("write to address"), "{error}");
}

#[test]
fn a_copy_or_comparison_that_runs_past_a_block_is_a_runtime_trap() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    for access in [
        "memcpy(into.data, q, 64);",
        "memcmp(into.data, q, 64);",
        "large := cast(*[64] u8) q; into = large.*;",
    ] {
        let source = format!(
            "{MALLOC}\
             memcpy :: (dest: *void, source: *void, count: s64) #intrinsic;\n\
             memcmp :: (a: *void, b: *void, count: s64) -> s16 #intrinsic;\n\
             use :: () -> s64 {{\n\
                into: [64] u8;\n\
                q := cast(*u8) malloc(16); {access}\n\
                return into[0];\n\
             }}\n#run use();\nmain :: () {{}}"
        );
        let error = compile(&source).expect_err("the overrun must trap");

        assert!(error.contains("heap buffer overflow"), "{access}: {error}");
    }
}
