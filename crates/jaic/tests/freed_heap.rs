//! A compile-time program that uses a block after freeing it gets a trap, not freed host memory.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use test_support::bootstrap;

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

#[test]
fn an_access_past_the_end_of_a_live_block_is_a_runtime_trap() {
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
