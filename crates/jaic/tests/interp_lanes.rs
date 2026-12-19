//! A vector operation of `Extensions/SIMD` runs in the interpreter as one step, not one per lane.
//!
//! Compile-time code has a budget of blocks it may run (`Options::eval_step_limit`), so the
//! budget shows how many an operation takes: a call of a `@Lanes` procedure takes none, and the
//! same work written as a loop over the lanes takes many.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

/// The blocks one compile-time evaluation may run: more than the vector loop below needs, far
/// fewer than the same work lane by lane.
const LIMIT: u64 = 6000;

fn compile(source: &str) -> Result<(), String> {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    options.eval_step_limit = Some(LIMIT);
    let mut c = Compiler::new(options, Arc::new(NativeFs));

    c.compile_sources(&[ProgramSource::String(source.into())])
        .map_err(|e| e.render(&c.src.sources))
}

#[test]
fn a_search_over_many_chunks_stays_inside_a_small_budget() {
    // Each round is a splat, eight-lane and byte comparisons, a combination of masks and a
    // reduction: about thirty lane operations a round, so a few hundred blocks if each took
    // one per lane.
    compile(
        r#"
SIMD :: #import "Extensions/SIMD";
using SIMD;

count :: () -> int {
    text := "the quick brown fox jumps over the lazy dog, and then some!!";
    chunk := load(u8x16, text);
    hits := 0;

    for 1..300 {
        spaces := eq(chunk, #char " ");
        commas := eq(chunk, splat(u8x16, #char ","));
        either := spaces | commas;
        both := spaces & commas;
        if any(either) && !any(both) hits += count_true(either);
        if all(ne(chunk, 0)) hits += 1;
        hits += first_true(spaces);
    }

    return hits;
}

result :: #run count();

// The same on lanes taken one at a time, to compare with.
check :: () -> int {
    text := "the quick brown fox jumps over the lazy dog, and then some!!";
    hits := 0;

    for 1..300 {
        spaces, either := 0, 0;
        first := -1;

        for 0..15 {
            c := text[it];
            if c == #char " " {
                spaces += 1;
                if first < 0 first = it;
            }
            if c == #char " " || c == #char "," either += 1;
        }

        if either > 0 hits += either;
        hits += 1;
        hits += first;
    }

    return hits;
}

#assert result == check();
main :: () {}
"#,
    )
    .unwrap();
}

#[test]
fn the_same_work_lane_by_lane_goes_over_it() {
    let error = compile(
        r"
total :: () -> int {
    lanes: [16] u8;
    other: [16] u8;
    hits := 0;

    for 1..600 {
        for 0..15 {
            lanes[it] = cast(u8) it;
            other[it] = ifx lanes[it] == 3 then cast(u8) 255 else cast(u8) 0;
            hits += other[it] & 1;
        }
    }

    return hits;
}

result :: #run total();
main :: () {}
",
    )
    .unwrap_err();

    assert!(error.contains("execution budget exhausted"), "{error}");
}
