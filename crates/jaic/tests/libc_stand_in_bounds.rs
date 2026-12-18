//! The sandbox's `memcpy`, `memmove`, `memset`, `memcmp`, `strlen`, `strcmp` and `strncmp` stand-ins check every byte they touch
//! against the interpreter's memory, and the compile-time error names the call.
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

const DECLS: &str = "libc :: #library,system \"c\";\n\
    malloc :: (size: u64) -> *void #foreign libc;\n\
    memcpy :: (to: *void, from: *void, n: u64) -> *void #foreign libc;\n\
    memcmp :: (a: *void, b: *void, n: u64) -> s32 #foreign libc;\n\
    memmove :: (to: *void, from: *void, n: u64) -> *void #foreign libc;\n\
    memset :: (to: *void, value: s32, n: u64) -> *void #foreign libc;\n\
    strncmp :: (a: *u8, b: *u8, n: u64) -> s32 #foreign libc;\n\
    strlen :: (s: *u8) -> u64 #foreign libc;\n\
    strcmp :: (a: *u8, b: *u8) -> s32 #foreign libc;\n\
    block :: (fill: u8) -> *u8 {\n\
        p := cast(*u8) malloc(16);\n\
        for 0..15 p[it] = fill;\n\
        return p;\n\
    }\n\
    dead :: () -> *u8 { local: [16] u8; for 0..15 local[it] = 65; return local.data; }\n\
    nowhere :: () -> *u8 { return cast(*u8) 0x7000_0000_0000_0000; }\n";

/// Runs `call` in compile-time code and returns the error it ended with.
fn failure(call: &str) -> String {
    let source = format!("{DECLS}use :: () -> s64 {{ {call} }}\n#run use();\nmain :: () {{}}");

    compile(&source).expect_err(&format!("`{call}` must be a compile-time error"))
}

/// Every `calls` entry fails with an error that says `what` and names `symbol`.
fn assert_traps(symbol: &str, what: &str, calls: &[&str]) {
    for call in calls {
        let error = failure(call);

        assert!(error.contains(what), "{call}: {error}");
        assert!(
            error.contains(&format!("`{symbol}`")),
            "{call} does not name `{symbol}`: {error}"
        );
    }
}

#[test]
fn strlen_checks_every_byte_it_reads() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    assert_traps(
        "strlen",
        "heap buffer overflow",
        &["return cast(s64) strlen(block(65));"],
    );
    assert_traps(
        "strlen",
        "null pointer dereference",
        &["return cast(s64) strlen(cast(*u8) 0);"],
    );
    assert_traps(
        "strlen",
        "use of stack memory after its procedure returned",
        &["p := dead(); return cast(s64) strlen(p);"],
    );
    assert_traps(
        "strlen",
        "no memory has",
        &["return cast(s64) strlen(nowhere());"],
    );
}

#[test]
fn strcmp_checks_every_byte_it_reads() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    assert_traps(
        "strcmp",
        "heap buffer overflow",
        &["return cast(s64) strcmp(block(65), block(65));"],
    );
    assert_traps(
        "strcmp",
        "null pointer dereference",
        &[
            "return cast(s64) strcmp(cast(*u8) 0, block(65));",
            "return cast(s64) strcmp(block(65), cast(*u8) 0);",
        ],
    );
    assert_traps(
        "strcmp",
        "use of stack memory after its procedure returned",
        &["p := dead(); return cast(s64) strcmp(p, p);"],
    );
}

#[test]
fn memcmp_checks_every_byte_it_reads() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    assert_traps(
        "memcmp",
        "heap buffer overflow",
        &["return cast(s64) memcmp(block(1), block(1), 17);"],
    );
    assert_traps(
        "memcmp",
        "null pointer dereference",
        &[
            "return cast(s64) memcmp(cast(*u8) 0, block(1), 4);",
            "return cast(s64) memcmp(block(1), cast(*u8) 8, 4);",
        ],
    );
    assert_traps(
        "memcmp",
        "use of stack memory after its procedure returned",
        &["p := dead(); return cast(s64) memcmp(p, p, 4);"],
    );
    assert_traps(
        "memcmp",
        "no memory has",
        &["return cast(s64) memcmp(nowhere(), nowhere(), 4);"],
    );
}

#[test]
fn memcpy_checks_every_byte_it_reads_and_writes() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    assert_traps(
        "memcpy",
        "heap buffer overflow",
        &[
            "memcpy(block(1), block(2), 17); return 0;",
            "memcpy(block(1), block(2), 32); return 0;",
        ],
    );
    assert_traps(
        "memcpy",
        "null pointer dereference",
        &[
            "memcpy(cast(*u8) 0, block(2), 4); return 0;",
            "memcpy(block(1), cast(*u8) 0, 4); return 0;",
        ],
    );
    assert_traps(
        "memcpy",
        "use of stack memory after its procedure returned",
        &[
            "p := dead(); memcpy(block(1), p, 4); return 0;",
            "p := dead(); memcpy(p, block(1), 4); return 0;",
        ],
    );
    assert_traps(
        "memcpy",
        "read-only memory",
        &["memcpy(\"literal\".data, block(1), 4); return 0;"],
    );
    assert_traps(
        "memcpy",
        "no memory has",
        &["memcpy(block(1), nowhere(), 4); return 0;"],
    );
}

#[test]
fn memmove_checks_every_byte_it_reads_and_writes() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    assert_traps(
        "memmove",
        "heap buffer overflow",
        &[
            "memmove(block(1), block(2), 17); return 0;",
            "memmove(block(1), block(2), 32); return 0;",
        ],
    );
    assert_traps(
        "memmove",
        "null pointer dereference",
        &[
            "memmove(cast(*u8) 0, block(2), 4); return 0;",
            "memmove(block(1), cast(*u8) 0, 4); return 0;",
        ],
    );
    assert_traps(
        "memmove",
        "use of stack memory after its procedure returned",
        &[
            "p := dead(); memmove(block(1), p, 4); return 0;",
            "p := dead(); memmove(p, block(1), 4); return 0;",
        ],
    );
    assert_traps(
        "memmove",
        "read-only memory",
        &["memmove(\"literal\".data, block(1), 4); return 0;"],
    );
    assert_traps(
        "memmove",
        "no memory has",
        &["memmove(block(1), nowhere(), 4); return 0;"],
    );
}

#[test]
fn memset_checks_every_byte_it_writes() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    assert_traps(
        "memset",
        "heap buffer overflow",
        &[
            "memset(block(1), 0, 17); return 0;",
            "p := block(1); memset(p + 8, 0, 9); return 0;",
        ],
    );
    assert_traps(
        "memset",
        "null pointer dereference",
        &["memset(cast(*u8) 0, 0, 4); return 0;"],
    );
    assert_traps(
        "memset",
        "use of stack memory after its procedure returned",
        &["p := dead(); memset(p, 0, 4); return 0;"],
    );
    assert_traps(
        "memset",
        "read-only memory",
        &["memset(\"literal\".data, 0, 4); return 0;"],
    );
    assert_traps(
        "memset",
        "no memory has",
        &["memset(nowhere(), 0, 4); return 0;"],
    );
}

#[test]
fn strncmp_checks_every_byte_it_reads_up_to_the_limit() {
    if !jaic::interp::has_heap_arena() {
        return;
    }

    assert_traps(
        "strncmp",
        "heap buffer overflow",
        &[
            "return cast(s64) strncmp(block(65), block(65), 17);",
            "return cast(s64) strncmp(block(65), block(65), 1000);",
        ],
    );
    assert_traps(
        "strncmp",
        "null pointer dereference",
        &[
            "return cast(s64) strncmp(cast(*u8) 0, block(65), 4);",
            "return cast(s64) strncmp(block(65), cast(*u8) 0, 4);",
        ],
    );
    assert_traps(
        "strncmp",
        "use of stack memory after its procedure returned",
        &["p := dead(); return cast(s64) strncmp(p, p, 4);"],
    );
    assert_traps(
        "strncmp",
        "no memory has",
        &["return cast(s64) strncmp(nowhere(), nowhere(), 4);"],
    );
}

#[test]
fn the_stand_ins_accept_every_access_that_stays_in_memory() {
    let source = format!(
        "{DECLS}use :: () -> s64 {{\n\
            a := block(65); a[15] = 0; b := block(65); b[15] = 0;\n\
            local: [8] u8; for 0..6 local[it] = 66; local[7] = 0;\n\
            memcpy(a, b, 16); memcpy(a, \"literal\".data, 4); memcpy(cast(*u8) 8, a, 0);\n\
            memmove(a + 1, a, 15); memmove(a, a + 1, 15); memmove(cast(*u8) 8, a, 0);\n\
            memset(a, 65, 15); memset(cast(*u8) 8, 0, 0); a[15] = 0; b[15] = 0;\n\
            for 0..14 b[it] = 65;\n\
            memset(b, 66, 0);\n\
            return cast(s64) strlen(a) + cast(s64) strcmp(a, b) + cast(s64) memcmp(a, b, 16)\n\
                + cast(s64) strncmp(a, b, 16) + cast(s64) strncmp(block(1), block(1), 16) + cast(s64) strncmp(cast(*u8) 8, cast(*u8) 8, 0)\n\
                + cast(s64) strlen(local.data) + cast(s64) strlen(\"abc\\0\".data);\n\
         }}\n#run use();\nmain :: () {{}}"
    );

    compile(&source).unwrap();
}
