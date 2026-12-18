//! Pairs of ops that the interpreter runs in one dispatch: array indexing and field loads give the
//! same answers and the same failures as the ops one by one.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

fn compile(source: &str) -> Result<(), String> {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));

    c.compile_sources(&[ProgramSource::String(source.into())])
        .map_err(|e| e.render(&c.src.sources))
}

#[test]
fn indexing_sums_and_walks_agree_with_the_plain_loops() {
    compile(
        r"
Cell :: struct { a: s64; b: s64; c: u8; }
run :: () -> s64 {
    grid: [16] Cell;
    for i: 0..15 { grid[i].a = i; grid[i].b = i * 3; grid[i].c = cast(u8) i; }
    total: s64 = 0;
    for rep: 0..9 {
        for i: 0..15 {
            j := (i + rep) % 16;
            total += grid[j].a + grid[i].b + grid[j].c;
            k := i + 1;
            k += 2;
            total += k;
        }
    }
    return total;
}
#assert run() == 7680;
main :: () {}
",
    )
    .unwrap();
}

#[test]
fn an_index_out_of_range_still_fails_at_the_indexing() {
    let message = compile(
        r"
at :: (a: [4] s64, i: s64) -> s64 { return a[i] + a[i + 1]; }
#run at(.[1, 2, 3, 4], 3);
main :: () {}
",
    )
    .expect_err("the second index is out of bounds");

    assert!(message.contains("bounds"), "{message}");
}
