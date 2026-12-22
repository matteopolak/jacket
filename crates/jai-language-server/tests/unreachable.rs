//! Code that can never run is reported as an `unreachable_statements` warning, which editors fade.
use jai_language_server::{DiagnosticCode, DiagnosticSeverity};
use test_support::lsp::{at_offset, lean_session, session, uri};

/// The text of every warned range of `source`, without its final `;`, in order.
fn faded(source: &str) -> Vec<String> {
    faded_in(lean_session(), source)
}

/// `faded` in session `s`.
fn faded_in(s: jai_language_server::Session, source: &str) -> Vec<String> {
    ranges_in(s, source, Kind::Dead)
}

/// `dimmed` in session `s`.
fn dimmed_in(s: jai_language_server::Session, source: &str) -> Vec<String> {
    ranges_in(s, source, Kind::Inactive)
}

#[derive(PartialEq)]
enum Kind {
    Dead,
    Inactive,
}

fn ranges_in(mut s: jai_language_server::Session, source: &str, kind: Kind) -> Vec<String> {
    s.open(uri(), 1, source.into()).unwrap();
    ranges_of(&s, &uri(), source, kind)
}

/// The ranges of `kind` the open document `uri` (with text `source`) is shown with.
fn ranges_of(
    s: &jai_language_server::Session,
    uri: &jai_language_server::DocumentUri,
    source: &str,
    kind: Kind,
) -> Vec<String> {
    let lines: Vec<&str> = source.split('\n').collect();
    let offset = |line: u32, character: u32| -> usize {
        lines[..line as usize]
            .iter()
            .map(|l| l.len() + 1)
            .sum::<usize>()
            + character as usize
    };
    let mut found = Vec::new();

    for d in s.diagnostics(uri).unwrap() {
        let (code, severity) = match kind {
            Kind::Dead => (
                DiagnosticCode::rule("unreachable_statements"),
                DiagnosticSeverity::Warning,
            ),
            Kind::Inactive => (DiagnosticCode::Inactive, DiagnosticSeverity::Hint),
        };

        if d.code != code {
            continue;
        }

        assert_eq!(d.severity, severity);
        let start = offset(d.range.start.line, d.range.start.character);
        let end = offset(d.range.end.line, d.range.end.character);

        found.push(source[start..end].trim().trim_end_matches(';').to_string());
    }

    found
}

#[test]
fn statements_after_return_break_and_continue_fade_once_per_block() {
    let faded = faded(
        r"main :: () {
    n := 0;
    while n < 3 {
        n += 1;
        if n == 2 { continue; first_skipped := 1; second_skipped := 2; }
        if n == 3 { break; after_break := 1; }
    }
    return;
    after_return := 1;
    more := 2;
}
",
    );

    assert_eq!(
        faded,
        [
            "first_skipped := 1; second_skipped := 2",
            "after_break := 1",
            "after_return := 1;\n    more := 2",
        ]
    );
}

#[test]
fn a_return_in_one_branch_leaves_the_rest_reachable() {
    let source = r"f :: (flag: bool) -> int {
    if flag { return 1; }
    live := 2;
    return live;
}
main :: () { f(true); }
";

    assert_eq!(faded(source), Vec::<String>::new());
}

#[test]
fn code_after_an_if_whose_branches_both_exit_fades() {
    let source = r"f :: (flag: bool) -> int {
    if flag { return 1; } else { return 2; }
    dead := 3;
}
main :: () { f(true); }
";

    assert_eq!(faded(source), ["dead := 3"]);
}

#[test]
fn loops_that_nothing_breaks_out_of_end_the_block() {
    let source = r"spin :: () {
    while true { }
    after_spin := 1;
}
spin_int :: () {
    while 1 { }
    after_int := 1;
}
leaves :: () {
    while true { break; }
    reached := 1;
}
leaves_deep :: (flag: bool) {
    while true { if flag { break; } }
    still_reached := 1;
}
inner_break_only :: () {
    while true { for 0..3 { break; } }
    after_inner := 1;
}
main :: () { leaves(); leaves_deep(true); }
";

    assert_eq!(
        faded(source),
        ["after_spin := 1", "after_int := 1", "after_inner := 1"]
    );
}

#[test]
fn a_labelled_break_counts_for_the_loop_it_names() {
    let source = r"main :: (flag: bool) {
    while :outer true {
        while true {
            if flag { break outer; }
        }
        never := 1;
    }
    after_outer := 2;
}
";

    assert_eq!(faded(source), ["never := 1"]);
}

#[test]
fn defer_bodies_are_not_after_the_return() {
    let source = r"main :: () {
    count := 0;
    defer count += 1;
    return;
    dead := 1;
}
";

    assert_eq!(faded(source), ["dead := 1"]);
}

#[test]
fn static_if_fades_the_arm_that_was_not_taken_with_its_header() {
    let source = r"main :: () {
    #if false {
        off := 1;
    } else {
        on := 2;
    }
    #if true {
        shown := 3;
    } else {
        hidden := 4;
    }
    #if 1 == 2 { a := 5; } else #if true { b := 6; } else { c := 7; }
    #if true { d := 8; } else #if false { e := 9; } else { f := 10; }
    #if false { g := 11; } else #if false { h := 12; } else { i := 13; }
}
";

    assert_eq!(
        faded(source),
        [
            "#if false {\n        off := 1;\n    }",
            "else {\n        hidden := 4;\n    }",
            "#if 1 == 2 { a := 5; }",
            "else { c := 7; }",
            "else #if false { e := 9; } else { f := 10; }",
            "#if false { g := 11; }",
            "else #if false { h := 12; }",
        ]
    );
}

#[test]
fn an_inactive_os_branch_is_dimmed_without_a_warning() {
    let other = if cfg!(windows) {
        "LINUX"
    } else {
        "WINDOWS"
    };
    let source = format!(
        "#if OS == .{other} {{\n    only_there :: 1;\n}}\nmain :: () {{\n    #if OS == .{other} {{\n        x := 1;\n    }}\n}}\n"
    );

    assert_eq!(faded_in(session(), &source), Vec::<String>::new());
    assert_eq!(
        dimmed_in(session(), &source),
        [
            format!("#if OS == .{other} {{\n    only_there :: 1;\n}}"),
            format!("#if OS == .{other} {{\n        x := 1;\n    }}"),
        ]
    );
}

#[test]
fn an_inactive_else_and_a_nested_inactive_arm_are_dimmed_and_code_after_return_still_warns() {
    let other = if cfg!(windows) {
        "LINUX"
    } else {
        "WINDOWS"
    };
    let source = format!(
        "main :: () {{\n    #if OS != .{other} {{\n        here := 1;\n    }} else {{\n        elsewhere := 2;\n    }}\n    #if OS != .{other} {{\n        #if OS == .{other} {{\n            inner := 3;\n        }}\n    }}\n    return;\n    after := 4;\n}}\n"
    );

    assert_eq!(faded_in(session(), &source), ["after := 4"]);
    assert_eq!(
        dimmed_in(session(), &source),
        [
            "else {\n        elsewhere := 2;\n    }".to_string(),
            format!("#if OS == .{other} {{\n            inner := 3;\n        }}"),
        ]
    );
}

#[test]
fn a_condition_made_of_literals_warns_and_one_made_from_the_target_dims() {
    let other = if cfg!(windows) {
        "LINUX"
    } else {
        "WINDOWS"
    };
    let source = format!(
        "ELSEWHERE :: OS == .{other};\nmain :: () {{\n    #if 1 == 2 {{ literal := 1; }}\n    #if ELSEWHERE {{ derived := 2; }}\n}}\n"
    );

    assert_eq!(
        faded_in(session(), &source),
        ["#if 1 == 2 { literal := 1; }"]
    );
    assert_eq!(
        dimmed_in(session(), &source),
        ["#if ELSEWHERE { derived := 2; }"]
    );
}

#[test]
fn an_arm_chosen_by_the_testing_constant_is_dimmed() {
    // `TESTING` of `Extensions/Testing` is a program parameter that `jacket test` sets.
    let module = "#module_parameters()(TESTING := false);\nhelper :: () {}\n";
    let main = "#import \"Tools\";\nmain :: () {\n    #if TESTING { only_in_tests := 1; }\n    helper();\n}\n";
    let mut s = test_support::lsp::virtual_session(
        &[
            ("/testing/modules/Tools/module.jai", module),
            ("/testing/main.jai", main),
            ("/testing/prelude/module.jai", ""),
        ],
        &["/testing/modules"],
        Some("/testing/prelude/module.jai"),
    );
    let main_uri = test_support::lsp::file_uri("/testing/main.jai");

    s.open(main_uri.clone(), 1, main.into()).unwrap();
    assert_eq!(
        ranges_of(&s, &main_uri, main, Kind::Dead),
        Vec::<String>::new()
    );
    assert_eq!(
        ranges_of(&s, &main_uri, main, Kind::Inactive),
        ["#if TESTING { only_in_tests := 1; }"]
    );
}

#[test]
fn an_arm_chosen_by_a_module_parameter_is_dimmed() {
    let module = "#module_parameters (DEBUG: bool = false);\nlog :: () {\n    #if DEBUG { verbose := 1; }\n}\n";
    let main = "Tools :: #import \"Tools\";\nmain :: () { Tools.log(); }\n";
    let mut s = test_support::lsp::virtual_session(
        &[
            ("/params/modules/Tools/module.jai", module),
            ("/params/main.jai", main),
            ("/params/prelude/module.jai", ""),
        ],
        &["/params/modules"],
        Some("/params/prelude/module.jai"),
    );
    let main_uri = test_support::lsp::file_uri("/params/main.jai");
    let module_uri = test_support::lsp::file_uri("/params/modules/Tools/module.jai");

    s.open(main_uri, 1, main.into()).unwrap();
    s.open(module_uri.clone(), 1, module.into()).unwrap();
    assert_eq!(
        ranges_of(&s, &module_uri, module, Kind::Dead),
        Vec::<String>::new()
    );
    assert_eq!(
        ranges_of(&s, &module_uri, module, Kind::Inactive),
        ["#if DEBUG { verbose := 1; }"]
    );
}

#[test]
fn if_on_a_constant_fades_the_branch_it_rules_out() {
    let source = r"NEVER :: false;
ALWAYS :: true;
main :: (flag: bool) {
    if false { a := 1; }
    if NEVER { b := 2; } else { b_else := 2; }
    if ALWAYS { c := 3; } else { c_else := 3; }
    if flag { d := 4; } else { d_else := 4; }
    x := ifx ALWAYS then 1 else 2;
    while false { never_runs := 5; }
}
";

    assert_eq!(
        faded(source),
        ["a := 1", "b := 2", "c_else := 3", "2", "never_runs := 5"]
    );
}

#[test]
fn comparisons_a_type_decides_fade_the_branch_they_rule_out() {
    let source = r"main :: (u: u64, s: s64, byte: u8, small: s8, other: u64) {
    if u >= 0 { a := 1; } else { a_else := 1; }
    if s >= 0 { b := 2; } else { b_else := 2; }
    if byte > 255 { c := 3; }
    if small < -128 { d := 4; }
    if byte == 300 { e := 5; }
    if u < 0 { f := 6; }
    if 0 > u { g := 7; }
    if u >= other { h := 8; } else { h_else := 8; }
}
";

    assert_eq!(
        faded(source),
        [
            "a_else := 1",
            "c := 3",
            "d := 4",
            "e := 5",
            "f := 6",
            "g := 7"
        ]
    );
}

#[test]
fn intervals_follow_arithmetic_and_casts() {
    let source = r"main :: (x: u64, y: s64, z: u8) {
    if (x & 0xF) > 20 { masked := 1; }
    if (x & 0xF) > 14 { masked_live := 1; }
    if cast(u8) y < 300 { cast_live := 2; } else { cast_dead := 2; }
    if z + 1 > 255 { sum_wrapped := 3; }
    if (z >> 4) > 15 { shifted := 4; }
    if (z % 10) >= 10 { remainder := 5; }
    if !(z >= 0) { negated := 6; }
    if z >= 0 && x >= 0 { both := 7; } else { both_else := 7; }
    if z < 0 || x < 0 { either := 8; }
}
";

    assert_eq!(
        faded(source),
        [
            "masked := 1",
            "cast_dead := 2",
            "sum_wrapped := 3",
            "shifted := 4",
            "remainder := 5",
            "negated := 6",
            "both_else := 7",
            "either := 8",
        ]
    );
}

#[test]
fn a_branch_narrows_the_locals_its_condition_constrains() {
    let source = r"main :: (x: s64) {
    if x > 10 {
        if x < 5 { impossible := 1; }
        if x < 20 { possible := 2; }
    } else {
        if x > 10 { also_impossible := 3; }
    }
    while x < 3 {
        if x >= 3 { in_loop := 4; }
        break;
    }
}
";

    assert_eq!(
        faded(source),
        ["impossible := 1", "also_impossible := 3", "in_loop := 4"]
    );
}

#[test]
fn narrowing_stops_where_the_local_may_change() {
    let source = r"bump :: (p: *s64) { p.* += 1; }
main :: (x: s64, y: s64) {
    if x > 10 {
        x = 0;
        if x < 5 { reassigned := 1; }
    }
    if y > 10 {
        bump(*y);
        if y < 5 { by_pointer := 2; }
    }
}
";

    assert_eq!(faded(source), Vec::<String>::new());
}

#[test]
fn a_switch_fades_cases_its_value_cannot_select_and_ends_when_all_exit() {
    let source = r"Mode :: enum { A; B; }
pick :: (m: Mode) -> int {
    if #complete m == {
        case .A; return 1;
        case .B; return 2;
    }
    dead_after := 3;
}
narrow :: (x: s64) {
    if x > 10 {
        if x == {
            case 3; excluded := 1;
            case 20; selected := 2;
        }
    }
}
main :: () { pick(.A); narrow(1); }
";

    assert_eq!(faded(source), ["dead_after := 3", "excluded := 1"]);
}

#[test]
fn a_through_case_flows_into_the_next() {
    let source = r"main :: (x: s64) {
    if x > 10 {
        if x == {
            case 20; first := 1; #through;
            case 3; reached_by_falling := 2;
        }
    }
}
";

    assert_eq!(faded(source), Vec::<String>::new());
}

#[test]
fn a_through_in_the_last_case_leaves_the_switch() {
    let source = r"main :: (x: s64) {
    if x == {
        case; return;
        case 3; #through;
    }
    reached := 1;
}
";

    assert_eq!(faded(source), Vec::<String>::new());
}

#[test]
fn a_polymorphic_body_fades_only_what_every_instance_rules_out() {
    let source = r"check :: (v: $T) {
    if v >= 0 { positive := 1; } else { negative := 2; }
}
only_unsigned :: (v: $T) {
    if v >= 0 { positive_only := 1; } else { never_negative := 2; }
}
main :: () {
    check(cast(u8) 1);
    check(cast(s32) 1);
    only_unsigned(cast(u8) 1);
    only_unsigned(cast(u16) 1);
}
";

    assert_eq!(faded(source), ["never_negative := 2"]);
}

#[test]
fn faded_branches_keep_hover_and_definition() {
    let source = r"main :: (u: u64) {
    outer := 5;
    if false {
        inside_false := outer + 1;
        broken_but_dead := missing_name;
    }
    if u >= 0 { live := 1; } else {
        inside_else := outer * 2;
    }
}
";
    let mut s = lean_session();

    s.open(uri(), 1, source.into()).unwrap();

    for (needle, expected) in [
        ("inside_false", "inside_false: s64"),
        ("inside_else", "inside_else: s64"),
    ] {
        let hover = s
            .hover(&uri(), at_offset(source, needle, 2))
            .unwrap()
            .expect(needle);

        assert!(hover.contents.value.contains(expected), "{hover:?}");
    }

    for needle in ["outer + 1", "outer * 2"] {
        let defs = s.definition(&uri(), at_offset(source, needle, 1)).unwrap();

        assert_eq!(defs.len(), 1, "{needle}");
        assert_eq!(defs[0].range.start.line, 1);
    }

    let errors: Vec<_> = s
        .diagnostics(&uri())
        .unwrap()
        .into_iter()
        // `u >= 0` is the always-true condition under test, so its lint is expected.
        .filter(|d| d.severity == DiagnosticSeverity::Error && d.code == DiagnosticCode::Check)
        .collect();

    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn an_early_exit_narrows_the_rest_of_the_block() {
    let source = r"main :: (x: s64, y: s64, z: s64) {
    if x < 0 { return; }
    if x < 0 { after_return := 1; }
    while true {
        if y > 5 { break; }
        if y > 5 { after_break := 2; }
        if y < 3 { y_live := 3; }
    }
    if z < 0 { return; }
    z = -1;
    if z < 0 { reassigned_live := 4; }
}
";

    assert_eq!(faded(source), ["after_return := 1", "after_break := 2"]);
}

#[test]
fn a_mixed_declaration_assigns_like_an_assignment() {
    let source = r"pair :: () -> s64, s64 { return 1, 2; }
main :: (z: s64) {
    if z < 0 { return; }
    ok:, z = true, -1;
    if z < 0 { reassigned_live := 1; }
    q: s64;
    if q != 0 { return; }
    a, q=, b := 1, 5, 2;
    if q == 0 { return; }
    x, y := pair();
}
";

    assert_eq!(faded(source), Vec::<String>::new());
}

#[test]
fn an_if_else_where_one_side_exits_narrows_too() {
    let source = r"main :: (x: s64) {
    if x > 3 { } else { return; }
    if x < 2 { impossible := 1; }
}
";

    assert_eq!(faded(source), ["impossible := 1"]);
}

#[test]
fn a_for_over_an_empty_range_fades_its_body() {
    let source = r"main :: (n: s64) {
    for 1..0 { empty := 1; }
    for 0..1 { once := 2; }
    for 5..n { unknown := 3; }
}
";

    assert_eq!(faded(source), ["empty := 1"]);
}

#[test]
fn the_editor_does_not_warn_of_a_missing_return_the_walk_rules_out() {
    let source = r"f :: (u: u8) -> int {
    if u >= 0 { return 1; }
}
main :: () { f(1); }
";
    let mut s = lean_session();

    s.open(uri(), 1, source.into()).unwrap();
    let warned = s
        .diagnostics(&uri())
        .unwrap()
        .iter()
        .any(|d| d.message.contains("not all control paths"));

    assert!(!warned);
}

#[test]
fn an_inactive_static_if_branch_still_has_syntax_tokens() {
    let source = "main :: () {\n    #if false {\n        value := 1 + other;\n    }\n}\n";
    let mut s = lean_session();

    s.open(uri(), 1, source.into()).unwrap();
    let tokens = s.semantic_tokens(&uri()).unwrap();

    assert!(tokens.iter().any(|t| t.position.line == 2), "{tokens:?}");
}

const EXIT: &str = "exit :: (status: s32) #foreign;\n";

#[test]
fn code_after_a_call_to_exit_fades() {
    let source = format!(
        "{EXIT}main :: () {{
    exit(1);
    dead := 1;
}}
"
    );

    assert_eq!(faded(&source), ["dead := 1"]);
}

#[test]
fn a_procedure_that_always_exits_ends_its_callers_block() {
    let source = format!(
        "{EXIT}fatal :: () {{ exit(2); }}
wrapper :: (flag: bool) {{
    if flag {{ fatal(); }} else {{ exit(3); }}
    after_both := 1;
}}
main :: () {{
    fatal();
    after_fatal := 2;
}}
other :: () {{
    wrapper(true);
    after_wrapper := 3;
}}
"
    );

    assert_eq!(
        faded(&source),
        ["after_both := 1", "after_fatal := 2", "after_wrapper := 3"]
    );
}

#[test]
fn a_procedure_with_a_path_that_returns_is_not_a_dead_end() {
    let source = format!(
        "{EXIT}sometimes :: (flag: bool) {{
    if flag exit(1);
}}
recursive :: () {{ recursive(); }}
main :: () {{
    sometimes(false);
    live := 1;
    recursive();
    also_live := 2;
}}
"
    );

    assert_eq!(faded(&source), Vec::<String>::new());
}

#[test]
fn a_procedure_that_returns_on_some_path_does_not_diverge_even_after_exit_calls() {
    let source = format!(
        "{EXIT}maybe :: (flag: bool) {{
    if flag {{ return; }}
    exit(1);
}}
main :: () {{
    maybe(true);
    live := 1;
}}
"
    );

    assert_eq!(faded(&source), Vec::<String>::new());
}

#[test]
fn a_loop_without_a_break_never_ends_but_one_that_breaks_does() {
    let source = format!(
        "{EXIT}spin :: () {{ while true {{ }} }}
leaves :: () {{ while true {{ break; }} }}
main :: () {{
    leaves();
    live := 1;
    spin();
    dead := 2;
}}
"
    );

    assert_eq!(faded(&source), ["dead := 2"]);
}


#[test]
fn os_tests_without_a_prelude_do_not_crash() {
    // Builtins are declared in no file; looking one up as a file must not crash.
    let source = "#if OS == .WINDOWS {\n    only_there :: 1;\n}\nmain :: () {\n    #if OS == .WINDOWS {\n        x := 1;\n    }\n}\n";

    assert_eq!(faded(source), Vec::<String>::new());
}

#[test]
fn empty_switch_cases_leave_following_code_reachable() {
    let source = r"Mode :: enum { A; B; }
other_stuff_here :: () {}
default_only :: (mode: Mode) {
    if mode == { case; }
    other_stuff_here();
    after_default := 1;
}
exhaustive :: (mode: Mode) {
    if #complete mode == {
        case .A;
        case .B; return;
    }
    after_empty_case := 2;
}
main :: () {
    default_only(.A);
    exhaustive(.A);
    after_calls := 3;
}
";

    assert_eq!(faded(source), Vec::<String>::new());
}

#[test]
fn an_empty_through_case_can_enter_an_otherwise_excluded_case() {
    let source = r"main :: (x: s64) {
    if x > 10 {
        if x == {
            case 20; #through;
            case 3; reached_by_falling := 1;
            case;
        }
        after_switch := 2;
    }
}
";

    assert_eq!(faded(source), Vec::<String>::new());
}

#[test]
fn excluded_empty_cases_do_not_make_terminating_switches_fall_through() {
    let source = r"main :: (x: s64) {
    if x > 10 {
        if x == {
            case 3;
            case; return;
        }
        after_terminating_switch := 1;
    }
}
";

    assert_eq!(faded(source), ["after_terminating_switch := 1"]);
}

#[test]
fn an_empty_exhaustive_case_does_not_suppress_a_missing_return_warning() {
    let source = r"Mode :: enum { A; B; }
pick :: (mode: Mode) -> int {
    if #complete mode == {
        case .A;
        case .B; return 2;
    }
}
main :: () { pick(.A); }
";
    let mut session = lean_session();

    session.open(uri(), 1, source.into()).unwrap();
    assert!(
        session
            .diagnostics(&uri())
            .unwrap()
            .iter()
            .any(|d| d.message.contains("not all control paths return a value"))
    );
}

#[test]
fn static_if_arms_in_a_polymorphic_procedure_do_not_fade() {
    let source = r"describe :: (value: $T) -> int {
    #if T == int {
        return 1;
    } else {
        return 2;
    }
}
plain :: () -> int {
    #if false {
        return 3;
    }
    return 4;
}
main :: () {
    describe(5);
    plain();
}
";

    // Only `int` instantiates `describe`, which makes the `else` arm look dead; `plain` has
    // no type to vary, so its dead arm fades as before.
    assert_eq!(faded(source), ["#if false {\n        return 3;\n    }"]);
}

#[test]
fn a_branch_on_the_target_is_not_faded_on_any_target() {
    let source = r"main :: () {
    if OS == .WINDOWS { windows := 1; } else { not_windows := 1; }
    if OS != .WINDOWS { not_windows_again := 2; } else { windows_again := 2; }
    if OS == .LINUX { linux := 3; }
    if OS == .MACOS { macos := 4; }
    if CPU == .X64 { x64 := 5; } else { not_x64 := 5; }
    if CPU == .ARM64 { arm64 := 6; }
    if ARCHITECTURE == .X64 { arch_x64 := 7; } else { arch_other := 7; }
    if ARCHITECTURE == .ARM64 { arch_arm64 := 8; }
    if BUILD_OS == .WINDOWS { build_windows := 9; }
    if IS_CROSS_COMPILING { cross := 10; } else { native := 10; }
    if size_of(*u8) == 8 { wide := 11; } else { narrow := 11; }
    x := ifx OS == .WINDOWS then 1 else 2;
}
";

    assert_eq!(faded_in(session(), source), Vec::<String>::new());
}

#[test]
fn an_early_return_on_the_target_leaves_the_rest_reachable() {
    let source = r"leave_unless_linux :: () {
    if OS != .LINUX return;
    after_os := 1;
}
leave_on_windows :: () {
    if OS == .WINDOWS return;
    after_windows := 1;
}
leave_unless_x64 :: () {
    if CPU != .X64 return;
    after_cpu := 1;
}
leave_on_arm :: () {
    if ARCHITECTURE == .ARM64 { return; }
    after_arch := 1;
}
leave_otherwise :: () {
    if OS == .WINDOWS { return; } else { return; }
    after_both := 1;
}
main :: () {
    leave_unless_linux();
    leave_on_windows();
    leave_unless_x64();
    leave_on_arm();
    leave_otherwise();
}
";

    assert_eq!(faded_in(session(), source), ["after_both := 1"]);
}

#[test]
fn a_constant_made_from_the_target_is_not_faded() {
    let source = r"IS_WINDOWS :: OS == .WINDOWS;
IS_MAC_OR_LINUX :: OS == .MACOS || OS == .LINUX;
CONSISTENT :: IS_WINDOWS == IS_WINDOWS;
POINTER_BYTES :: size_of(*u8);
FIXED :: 3;
main :: () {
    LOCAL_WINDOWS :: OS == .WINDOWS;
    if IS_WINDOWS { a := 1; } else { a_else := 1; }
    if !IS_WINDOWS { b := 2; } else { b_else := 2; }
    if IS_MAC_OR_LINUX { c := 3; } else { c_else := 3; }
    if CONSISTENT { d := 4; }
    if POINTER_BYTES == 8 { e := 5; } else { e_else := 5; }
    if POINTER_BYTES > 100 { huge := 6; }
    if LOCAL_WINDOWS { f := 7; } else { f_else := 7; }
    if FIXED == 4 { g := 8; }
}
";

    assert_eq!(faded_in(session(), source), ["g := 8"]);
}

#[test]
fn code_no_target_reaches_still_fades_beside_target_checks() {
    let source = r"main :: () {
    if OS == .WINDOWS { windows := 1; }
    if false { dead := 2; }
    return;
    after_return := 4;
}
";

    assert_eq!(
        faded_in(session(), source),
        ["dead := 2", "after_return := 4"]
    );
}

#[test]
fn a_size_that_every_target_shares_still_fades() {
    let source = r#"Fixed :: struct { a: u8; b: u8; c: bool; }
Kind :: enum u8 { A; B; }
Nested :: struct { f: Fixed; list: [4] u8; kind: Kind; }
main :: () {
    if size_of(s64) > 1000 { int_size := 1; }
    if size_of(Fixed) > 1000 { fixed_size := 2; }
    if size_of(Nested) > 1000 { nested_size := 3; }
    if align_of(u8) > 1000 { byte_align := 4; }
    if align_of(Fixed) > 1000 { fixed_align := 5; }
    if offset_of(Fixed, "c") > 1000 { fixed_offset := 6; }
    if size_of([8] u8) > 1000 { bytes := 7; }
    if size_of(float64) > 1000 { float_size := 8; }
}
"#;

    assert_eq!(
        faded_in(session(), source),
        [
            "int_size := 1",
            "fixed_size := 2",
            "nested_size := 3",
            "byte_align := 4",
            "fixed_align := 5",
            "fixed_offset := 6",
            "bytes := 7",
            "float_size := 8",
        ]
    );
}

#[test]
fn a_size_that_a_target_changes_is_not_faded() {
    let source = r#"Pointing :: struct { a: s32; next: *Pointing; }
Padded :: struct { a: u8; b: s64; }
Holder :: struct { inner: Pointing; }
main :: () {
    if size_of(*u8) > 1000 { pointer := 1; }
    if size_of(string) > 1000 { text := 2; }
    if size_of([] s32) > 1000 { view := 3; }
    if size_of([..] s32) > 1000 { resizable := 4; }
    if size_of([4] *u8) > 1000 { pointers := 5; }
    if size_of(Pointing) > 1000 { with_pointer := 6; }
    if size_of(Holder) > 1000 { holding := 7; }
    if size_of(Padded) > 1000 { padded := 8; }
    if align_of(s64) > 1000 { wide_align := 9; }
    if align_of(Padded) > 1000 { padded_align := 10; }
    if offset_of(Padded, "b") > 1000 { padded_offset := 11; }
}
"#;

    assert_eq!(faded_in(session(), source), Vec::<String>::new());
}
