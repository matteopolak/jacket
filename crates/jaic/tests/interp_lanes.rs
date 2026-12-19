//! A vector operation of `Extensions/SIMD` runs in the interpreter as one step, not one per lane.
//!
//! Compile-time code has a budget of blocks it may run (`Options::eval_step_limit`), so the
//! budget shows how many an operation takes: a call of a procedure that is one loop over the
//! lanes takes none, and the same work written lane by lane takes many.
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

/// A vector type of this program, with the operations of `Extensions/SIMD` written for it.
const QUAD: &str = r"
Quad :: struct { lanes: [4] u32; }
QuadMask :: struct { lanes: [4] u32; }

operator + :: (a: Quad, b: Quad) -> Quad #no_aoc {
    result: Quad = ---;
    for 0..3 result.lanes[it] = a.lanes[it] + b.lanes[it];
    return result;
}

less :: (a: Quad, b: Quad) -> QuadMask {
    result: QuadMask = ---;
    for 0..3 result.lanes[it] = ifx a.lanes[it] < b.lanes[it] then ~cast(type_of(result.lanes[0])) 0 else 0;
    return result;
}

quad :: (value: u32) -> Quad {
    result: Quad = ---;
    for 0..3 result.lanes[it] = value;
    return result;
}
";

#[test]
fn a_procedure_of_the_program_that_is_a_loop_over_lanes_is_one_step() {
    compile(&format!(
        r"{QUAD}
total :: () -> u32 {{
    sum := quad(0);
    ones := quad(1);
    below := 0;

    for 1..400 {{
        sum = sum + ones;
        if less(sum, quad(200)).lanes[2] != 0 below += 1;
    }}

    return sum.lanes[3] + cast(u32) below;
}}

#assert #run total() == 599;
main :: () {{}}
"
    ))
    .unwrap();
}

#[test]
fn a_body_that_does_more_than_the_loop_runs_as_written() {
    // The extra statement is part of the procedure, so it must run.
    compile(&format!(
        r"{QUAD}
plus_seven :: (a: Quad, b: Quad) -> Quad #no_aoc {{
    result: Quad = ---;
    for 0..3 result.lanes[it] = a.lanes[it] + b.lanes[it];
    result.lanes[3] = 7;
    return result;
}}

#assert #run plus_seven(quad(1), quad(2)).lanes[3] == 7;
#assert #run plus_seven(quad(1), quad(2)).lanes[0] == 3;
main :: () {{}}
"
    ))
    .unwrap();
}

#[test]
fn a_loop_that_stops_short_runs_as_written() {
    compile(&format!(
        r"{QUAD}
short :: (a: Quad, b: Quad) -> Quad #no_aoc {{
    result: Quad = ---;
    result.lanes[3] = 9;
    for 0..2 result.lanes[it] = a.lanes[it] + b.lanes[it];
    return result;
}}

#assert #run short(quad(1), quad(2)).lanes[3] == 9;
main :: () {{}}
"
    ))
    .unwrap();
}

#[test]
fn a_checked_sum_is_not_one_step() {
    // Without `#no_aoc` the loop traps on overflow, which the one step would not.
    let error = compile(&format!(
        r"{QUAD}
checked :: (a: Quad, b: Quad) -> Quad {{
    result: Quad = ---;
    for 0..3 result.lanes[it] = a.lanes[it] + b.lanes[it];
    return result;
}}

total :: () -> u32 {{
    sum := quad(0);

    for 1..3000 sum = checked(sum, quad(1));

    return sum.lanes[0];
}}

result :: #run total();
main :: () {{}}
"
    ))
    .unwrap_err();

    assert!(error.contains("execution budget exhausted"), "{error}");
}
