//! A use of something marked deprecated warns (`deprecated_use`): a procedure or constant marked
//! `#deprecated`, with or without a message, at every use; a parameter marked `#deprecated` where
//! a call passes an argument for it. A deprecated alias with no message names what it stands for.
use jaic::diagnostics::Code;
use test_support::compiler::compile_with_stdlib;

/// Each `deprecated_use` warning of `source`, which must compile: its message and the help or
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
            (
                "`old_sum` is deprecated: use sum".to_string(),
                String::new()
            ),
            (
                "`OLD_LIMIT` is deprecated: use LIMIT".to_string(),
                String::new()
            ),
            (
                "`old_sum` is deprecated: use sum".to_string(),
                String::new()
            ),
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
        [(
            "`area` is deprecated: pass a Circle".to_string(),
            String::new()
        )]
    );
}

#[test]
fn an_overload_beside_an_imported_deprecated_one_does_not_warn() {
    // `free(string)` comes from Basic, the deprecated `free(*Foo)` is declared here: the call
    // picks Basic's, so nothing is deprecated.
    let found = deprecations(
        "#import \"Basic\";
        Foo :: struct { x: int; }
        free :: (v: *Foo) #deprecated \"free the fields\" { }
        main :: () { s := copy_string(\"abc\"); free(s); f: Foo; free(*f); }",
    );

    assert_eq!(
        found,
        [(
            "`free` is deprecated: free the fields".to_string(),
            String::new()
        )]
    );
}

#[test]
fn a_deprecated_parameter_warns_when_a_call_passes_it_by_name_or_position() {
    let found = deprecations(
        "f :: (a: int, fresh := 0, old_b := 0 #deprecated \"use fresh\", old_c := 0 #deprecated) -> int {
            return a + fresh + old_b + old_c;
        }
        main :: () {
            x := f(1) + f(1, 2) + f(1, old_b = 2) + f(1, 2, 3) + f(1, 2, 3, 4) + f(1, old_c = 4);
        }",
    );

    assert_eq!(
        found,
        [
            (
                "`old_b` is deprecated: use fresh".to_string(),
                String::new()
            ),
            (
                "`old_b` is deprecated: use fresh".to_string(),
                String::new()
            ),
            (
                "`old_b` is deprecated: use fresh".to_string(),
                String::new()
            ),
            (
                "`old_c` is deprecated".to_string(),
                "its doc comment says what to use instead".to_string()
            ),
            (
                "`old_c` is deprecated".to_string(),
                "its doc comment says what to use instead".to_string()
            ),
        ]
    );
}

#[test]
fn a_deprecated_alias_names_what_it_stands_for() {
    let found = deprecations(
        "#import \"Basic\";
        #import \"Compiler\";
        Vec :: struct { x: int; }
        Old_Vec :: Vec #deprecated;
        main :: () {
            a, b := 1, 2;
            Swap(*a, *b);
            t := get_time();
            context.allocator = __temporary_allocator;
            kind: Build_Output_Type = .EXECUTABLE;
            v: Old_Vec;
            args := compiler_get_command_line_arguments();
        }",
    );

    assert_eq!(
        found,
        [
            ("`Swap` is deprecated".to_string(), "use `swap`".to_string()),
            ("`get_time` is deprecated".to_string(), "use `seconds_since_init`".to_string()),
            ("`__temporary_allocator` is deprecated".to_string(), "use `temp`".to_string()),
            (
                "`Build_Output_Type` is deprecated".to_string(),
                "use `Build_Options.Output_Type`".to_string()
            ),
            ("`Old_Vec` is deprecated".to_string(), "use `Vec`".to_string()),
            (
                "`compiler_get_command_line_arguments` is deprecated: read `get_build_options().compile_time_command_line`".to_string(),
                String::new()
            ),
        ]
    );
}
