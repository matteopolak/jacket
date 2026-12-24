//! Values of a procedure that are never needed at the same time have one register in the
//! interpreter. Each procedure here has values enough for that, and gives what it would with a
//! register for each.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::fmt::Write;

use test_support::compiler::compile_with_stdlib;

/// A block that uses more registers than the interpreter leaves alone, and end with `sum` as it
/// was.
fn many_values() -> String {
    let mut text = String::from("{\n");

    for i in 0..60 {
        writeln!(
            text,
            "a{i} := sum * {i} + 3; b{i} := a{i} - 3; if b{i} != sum * {i} sum += 1;"
        )
        .unwrap();
    }

    text + "}"
}

fn compile(source: &str) -> Result<(), String> {
    let (compiler, result) = compile_with_stdlib(source);

    result.map_err(|error| error.render(&compiler.src.sources))
}

fn gives(body: &str, expected: i64) {
    let many = many_values();

    compile(&format!(
        "Kind :: enum {{ A; B; C; }}\n\
         run :: (n: int) -> int {{ sum := 0;\n{many}{body}\n{many} return sum; }}\n\
         #assert #run run(5) == {expected};\n\
         main :: () {{}}\n"
    ))
    .unwrap();
}

#[test]
fn a_local_keeps_its_value_from_one_round_of_a_loop_to_the_next() {
    // Only the first round writes `kept`. What every round makes before that must not take its
    // register.
    gives(
        "kept: int = ---;\n\
         for i: 1..n { t := i * 100; u := t * i + n; sum += u - t; if i == 1 kept = 7; sum += kept; }",
        (1..=5).map(|i| i * 100 * i + 5 - i * 100 + 7).sum(),
    );
}

#[test]
fn a_value_made_before_a_loop_lasts_through_all_its_rounds() {
    // Each round reads `before` and the parameter first. What it makes afterwards must not take
    // their registers.
    gives(
        "before := n * 11;\n\
         for i: 1..n { sum += before * n; t := i * 3; u := t * t + i; v := u * t; sum += v - u; }",
        (1..=5i64)
            .map(|i| {
                let (t, u) = (i * 3, i * 3 * i * 3 + i);

                55 * 5 + u * t - u
            })
            .sum(),
    );
}

#[test]
fn a_value_lasts_through_a_loop_inside_the_loop_that_reads_it() {
    gives(
        "for i: 1..n { sum += n; for j: 1..n { x := i * j; y := x + i; sum += y * x; } z := i * 7; sum += z * z; }",
        (1..=5i64)
            .map(|i| 5 + (1..=5).map(|j| (i * j + i) * i * j).sum::<i64>() + 49 * i * i)
            .sum(),
    );
}

#[test]
fn a_switch_in_a_loop_reaches_the_values_of_its_cases() {
    gives(
        "state := Kind.A; carried := 1;\n\
         for i: 1..n * 2 {\n\
             step := carried + i;\n\
             if #complete state == {\n\
                 case .A; next := step * 2; carried = next; state = .B;\n\
                 case .B; carried = step - 1; state = .C; #through;\n\
                 case .C; back := carried + 5; carried = back - i; state = ifx state == .C && i % 3 then Kind.A else .B;\n\
             }\n\
             sum += carried;\n\
         }",
        {
            let (mut state, mut carried, mut sum) = (0, 1i64, 0i64);

            for i in 1..=10 {
                let step = carried + i;

                if state == 0 {
                    carried = step * 2;
                    state = 1;
                } else {
                    if state == 1 {
                        carried = step - 1;
                        state = 2;
                    }

                    carried = carried + 5 - i;
                    state = i32::from(state != 2 || i % 3 == 0);
                }

                sum += carried;
            }

            sum
        },
    );
}

#[test]
fn results_and_parameters_go_to_registers_of_their_own() {
    let many = many_values();

    compile(&format!(
        "swap :: (a: int, b: int, c: int, d: int) -> int, int, int, int {{ sum := a;\n{many}\n\
             if sum != a return 0, 0, 0, 0; return d, c, b, a; }}\n\
         check :: () -> bool {{ a, b, c, d := swap(1, 2, 3, 4); a, b, c, d = swap(a, b, c, d); \
             return a == 1 && b == 2 && c == 3 && d == 4; }}\n\
         #assert #run check();\n\
         main :: () {{}}\n"
    ))
    .unwrap();
}

#[test]
fn a_failed_access_is_reported_at_its_line() {
    // Each line needs a pointer of its own only for itself, so the last one has a register that
    // an earlier line loaded through.
    let mut loads = String::new();

    for i in 0..80 {
        writeln!(loads, "sum += (good + n * {i}).*;").unwrap();
    }

    for access in ["sum += (bad + n + 1).*;", "(bad + n + 1).* = sum;"] {
        let source = format!(
            "read :: (good: *int, bad: *int, n: int) -> int {{ sum := 0;\n{loads}\
                 {access} // here\n\
                 return sum; }}\n\
             #run {{ x := 1; read(*x, null, 0); }}\n\
             main :: () {{}}\n"
        );
        let line = source.lines().position(|l| l.contains("// here")).unwrap() + 1;
        let message = compile(&source).unwrap_err();

        assert!(message.contains(&format!(":{line}:")), "{message}");
    }
}
