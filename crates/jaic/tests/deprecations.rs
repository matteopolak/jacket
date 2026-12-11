//! A use of something marked deprecated warns (`deprecated-use`): a procedure or constant marked
//! `#deprecated`, with or without a message, at every use; a member or parameter that carries
//! `@deprecated` where it is used.
use jaic::diagnostics::Code;
use test_support::compiler::compile_with_stdlib;

/// Each `deprecated-use` warning of `source`, which must compile: its message and the help or
/// suggestion that says what to do instead.
fn deprecations(source: &str) -> Vec<(String, String)> {
    let (compiler, result) = compile_with_stdlib(source);

    if let Err(e) = result {
        panic!("{}\n{source}", e.render(&compiler.src.sources));
    }

    compiler
        .diag
        .warnings
        .iter()
        .filter(|w| w.code == Code::DeprecatedUse)
        .map(|w| {
            let mut advice: Vec<&str> = w.help.iter().map(String::as_str).collect();

            advice.extend(w.suggestions().iter().map(|s| s.title.as_str()));
            (w.message.clone(), advice.join("; "))
        })
        .collect()
}

#[test]
fn a_procedure_marked_deprecated_warns_at_every_call_with_its_message() {
    let found = deprecations(
        "old_sum :: (a: int, b: int) -> int #deprecated \"use sum\" { return a + b; }
        old_negate :: (a: int) -> int #deprecated { return -a; }
        sum :: (a: int, b: int) -> int { return a + b; }
        OLD_LIMIT :: 10 #deprecated \"use LIMIT\";
        main :: () {
            x := old_sum(1, OLD_LIMIT);
            y := old_sum(x, sum(3, 4));
            z := old_negate(y);
        }",
    );

    assert_eq!(
        found,
        [
            ("`old_sum` is deprecated: use sum".to_string(), String::new()),
            ("`OLD_LIMIT` is deprecated: use LIMIT".to_string(), String::new()),
            ("`old_sum` is deprecated: use sum".to_string(), String::new()),
            (
                "`old_negate` is deprecated".to_string(),
                "its doc comment says what to use instead".to_string()
            ),
        ]
    );
}

#[test]
fn a_deprecated_overload_warns_only_where_a_call_picks_it() {
    let found = deprecations(
        "Circle :: struct { r: float; }
        area :: (r: float) -> float #deprecated \"pass a Circle\" { return 3 * r * r; }
        area :: (c: Circle) -> float { return 3 * c.r * c.r; }
        main :: () { a := area(2.0); b := area(Circle.{2}); }",
    );

    assert_eq!(
        found,
        [("`area` is deprecated: pass a Circle".to_string(), String::new())]
    );
}

#[test]
fn members_and_parameters_marked_with_the_note_still_warn() {
    let found = deprecations(
        "S :: struct { old: int; @deprecated new: int; }
        f :: (a: int, old_b := 0 @deprecated) -> int { return a + old_b; }
        main :: () { s: S; s.old = 1; n := f(1, old_b = 2) + s.new; }",
    );
    let messages: Vec<&str> = found.iter().map(|(m, _)| m.as_str()).collect();

    assert_eq!(messages, ["`old` is deprecated", "`old_b` is deprecated"]);
}
