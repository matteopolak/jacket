//! Overloads are ranked by how well a literal argument fits each candidate, and a call that two
//! candidates take equally well is an error.
//!
//! Cites: [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:18], [@jblow-stream-2023-03-29-programming-language-q, 0:59:59]
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

fn accepts(source: &str) {
    if let Err(message) = outcome(source) {
        panic!("{source}: {message}");
    }
}

fn ambiguous(source: &str) {
    let message = outcome(source).expect_err(source);

    assert!(
        message.contains("Procedure call matches")
            && message.contains("is ambiguous for these arguments"),
        "{source}: {message}"
    );
}

const FIELDS: &str = "
V :: struct { a: s32; }
W :: struct { a: s32; c: s32; }
take :: (p: V) -> s32 { return 1; }
take :: (p: W) -> s32 { return 2; }
";

#[test]
fn a_named_field_a_candidate_lacks_rules_it_out() {
    accepts(&format!(
        "{FIELDS} one :: #run take(.{{c = 1}}); two :: #run take(.{{a = 1}}); #assert(one == 2);"
    ));
}

const SHAPES: &str = "
V :: struct { a: s32; b: s32; }
W :: struct { a: s32; b: s32; c: s32 = 9; }
take :: (p: V) -> s32 { return 1; }
take :: (p: W) -> s32 { return 2; }
";

#[test]
fn the_candidate_the_values_fill_best_wins() {
    accepts(&format!(
        "{SHAPES}
        pair :: #run take(.{{1, 2}});
        triple :: #run take(.{{1, 2, 3}});
        typed :: #run take(V.{{1, 2}});
        #assert(pair == 1 && triple == 2 && typed == 1);"
    ));
}

#[test]
fn a_literal_that_says_nothing_about_its_shape_is_ambiguous() {
    ambiguous(&format!("{SHAPES} main :: () {{ take(.{{}}); }}"));
}

#[test]
fn null_and_array_literals_need_a_single_best_overload() {
    ambiguous("take :: (p: *s32) {} take :: (p: *u8) {} main :: () { take(null); }");
    ambiguous("take :: (p: [2] s32) {} take :: (p: [] s32) {} main :: () { take(.[1, 2]); }");
    // A typed argument matching one overload exactly is not ambiguous.
    accepts(
        "take :: (p: *s32) {} take :: (p: *u8) {} main :: () { x: s32; take(*x); take(null_u8()); } null_u8 :: () -> *u8 { return null; }",
    );
}

#[test]
fn values_beyond_the_positional_members_rule_a_candidate_out() {
    // `Vec3` has overlays, which take no value of their own.
    accepts(
        "Vec2 :: struct { x, y: float; }
        Vec3 :: struct { x, y, z: float; #overlay(x) xy: Vec2; #overlay(y) yz: Vec2; }
        Vec4 :: struct { x, y, z, w: float; #overlay(x) xyz: Vec3; #overlay(y) yzw: Vec3; #overlay(z) zw: Vec2; }
        pick :: (x: float) -> s32 { return 1; }
        pick :: (c: Vec3) -> s32 { return 3; }
        pick :: (c: Vec4) -> s32 { return 4; }
        four :: #run pick(.{1, 2, 3, 4});
        three :: #run pick(.{1, 2, 3});
        #assert(four == 4 && three == 3);",
    );
}

#[test]
fn a_value_that_cannot_be_stored_in_a_member_rules_a_candidate_out() {
    accepts(
        "Number :: struct { value: u8; extra: int = 6; }
        Flag :: struct { value: bool; }
        choose :: (item: Number) -> s32 { return 1; }
        choose :: (item: Flag) -> s32 { return 2; }
        number :: #run choose(.{ value = 7 });
        flag :: #run choose(.{ value = true });
        positional :: #run choose(.{ true });
        #assert(number == 1 && flag == 2 && positional == 2);",
    );
}

#[test]
fn a_typed_literal_and_a_code_argument_are_not_ambiguous() {
    accepts(
        "V :: struct { a: s32; }
        element :: (style := V.{}, body: Code = #code {}) #expand {}
        element :: (body: Code) #expand {}
        element :: (style: V, key: string) #expand {}
        main :: () { element(V.{ a = 1 }, #code { x := 1; }); }",
    );
}

#[test]
fn overloads_of_an_outer_scope_do_not_rival_a_nearer_one() {
    accepts(
        "E :: enum { A; B; }
        take :: (e: E) -> s32 { return 1; }
        main :: () {
            F :: enum { A; B; }
            take :: (f: F) -> s32 { return 2; }
            x := take(.A);
            #assert(type_of(x) == s32);
        }",
    );
}

#[test]
fn a_candidate_taking_the_argument_itself_beats_one_gathering_it_into_a_variadic() {
    accepts(
        "V :: struct { a: s32; }
        add :: (item: V) -> s32 { return 1; }
        add :: (items: ..V) -> s32 { return 2; }
        one :: #run add(.{ a = 1 });
        #assert(one == 1);",
    );
}

#[test]
fn polymorphic_overloads_that_fit_equally_are_ambiguous() {
    let arguments = [
        "5",
        "5.5",
        "\"text\"",
        "true",
        "V.{1, 2}",
        "s32.[1, 2, 3]",
        "null",
        "cast(u8) 3",
    ];

    for argument in arguments {
        ambiguous(&format!(
            "V :: struct {{ a: s32; b: s32; }}
            f :: (x: $T) -> s32 {{ return 1; }}
            f :: (x: $U) -> s32 {{ return 2; }}
            main :: () {{ f({argument}); }}"
        ));
    }

    // A header that pins down more of the type is not a tie.
    accepts(
        "f :: (x: *$T) -> s32 { return 1; }
        f :: (x: $U) -> s32 { return 2; }
        main :: () { v: s32; #assert(type_of(f(*v)) == s32); }",
    );
}

#[test]
fn polymorphic_overloads_of_another_shape_are_not_rivals() {
    // An empty variadic and a parameter list without one differ in shape.
    accepts(
        "add :: (array: *[..] $T) -> s32 { return 1; }
        add :: (array: *[..] $T, items: ..T) -> s32 { return 2; }
        main :: () { a: [..] s32; x := add(*a); #assert(type_of(x) == s32); }",
    );
    // A header with fewer polymorphic variables is the closer reading.
    accepts(
        "read :: (d: [] u8) -> s32 { return 1; }
        read :: (d: [] $T) -> s32 { return 2; }
        main :: () { d: [4] u8; x := read(d); #assert(type_of(x) == s32); }",
    );
}

#[test]
fn a_named_literal_leaves_members_with_initializers_to_them() {
    ambiguous(&format!(
        "{SHAPES} main :: () {{ take(.{{ a = 1, b = 2 }}); }}"
    ));
    // A member with no initializer is a shortfall, so the type without it is closer.
    accepts(&format!(
        "{FIELDS} one :: #run take(.{{ a = 1 }}); #assert(one == 1);"
    ));
}

#[test]
fn an_element_parameter_beats_a_constant_parameter_with_a_default() {
    accepts(
        "push :: (arr: *[..] $T, $flag := true) -> s32 { return 1; }
        push :: (arr: *[..] $T, elem: T) -> u8 { return 2; }
        main :: () {
            words: [..] string;
            a := push(*words, \"text\");
            #assert(type_of(a) == u8);
            number: s32;
            numbers: [..] s32;
            b := push(*numbers, number);
            #assert(type_of(b) == u8);
        }",
    );
}

#[test]
fn concrete_elements_rank_above_binders_in_implicit_generic_headers() {
    accepts(
        "Reader :: struct (K:Type) {value:K;}
        read :: (r:*Reader, data:[]u8) -> int {return 1;}
        read :: (r:*Reader, data:[]$T) -> int {return 2;}
        check :: () -> bool {
            r:Reader(s64); bytes:[]u8; words:[]u32;
            return read(*r,bytes)==1 && read(*r,words)==2;
        }
        #assert check();",
    );
}

const SCALED: &str = "
V3 :: struct { x, y, z: float; }
operator * :: (a: V3, s: float) -> V3 { return .{a.x * s, a.y * s, a.z * s}; }
twice :: (x: float) -> float { return x * 2; }
take :: (m: int, s: float) -> s32 { return 1; }
take :: (m: int, v: V3) -> s32 { return 2; }
";

#[test]
fn arithmetic_on_an_untyped_literal_only_fits_where_the_literal_does() {
    accepts(&format!(
        "{SCALED}
        by_literal :: #run take(0, .{{1, 1, 1}} * 2.0);
        by_call :: #run take(0, .{{1, 1, 1}} * twice(1));
        nested :: #run take(0, .{{1, 1, 1}} * 2.0 * twice(1));
        #assert(by_literal == 2 && by_call == 2 && nested == 2);"
    ));
}

/// `call` picks the overload with parameters `want`, whichever of the two is declared first.
fn picks(want: &str, other: &str, call: &str) {
    let chosen = format!("pick :: ({want}) -> s32 {{ return 1; }}\n");
    let passed = format!("pick :: ({other}) -> s32 {{ return 2; }}\n");

    for overloads in [format!("{chosen}{passed}"), format!("{passed}{chosen}")] {
        accepts(&format!("{overloads}N :: 10;\n#assert({call} == 1);"));
    }
}

#[test]
fn an_integer_literal_goes_to_the_tightest_parameter_that_holds_it() {
    // Cites: [@jblow-stream-2020-07-23-compiler-working-stuff, 2:04:03], [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 0:31:26]
    picks("x: u16", "x: u64", "pick(10)");
    picks("x: u64", "x: u16", "pick(68000)");
    picks("x: u8", "x: u32", "pick(10)");
    picks("x: s16", "x: s32", "pick(-10)");
    picks("x: s16", "x: u64", "pick(10)");
    picks("x: u8", "x: s32", "pick(200)");
    // A constant is as untyped as the number it names.
    picks("x: u16", "x: u64", "pick(N)");
    picks("x: u16", "x: u64", "pick(5 + 5)");
    picks("x: ..u16", "x: ..u64", "pick(1, 2)");
    picks("x: ..u64", "x: ..u16", "pick(1, 68000)");
}

#[test]
fn the_tightest_fit_needs_no_argument_to_fit_worse() {
    picks("x: u16, y: u16", "x: u64, y: u16", "pick(10, 10)");
    picks("x: u16, y: u8", "x: u64, y: u32", "pick(10, 10)");
    // The better conversion of a typed argument comes before the width of a literal.
    picks("x: u64, y: s32", "x: u16, y: s64", "pick(10, cast(s32) 1)");
    // The default integer type takes a literal as it is.
    picks("x: s64", "x: u8", "pick(1)");
}

#[test]
fn the_tightest_fit_applies_between_operator_overloads_and_macros() {
    for overloads in [["u64", "u16"], ["u16", "u64"]] {
        let [a, b] = overloads;

        accepts(&format!(
            "V :: struct {{ n: int; }}
            operator * :: (v: V, x: {a}) -> int {{ return size_of(type_of(x)); }}
            operator * :: (v: V, x: {b}) -> int {{ return size_of(type_of(x)); }}
            width :: (x: {a}) -> int #expand {{ return size_of(type_of(x)); }}
            width :: (x: {b}) -> int #expand {{ return size_of(type_of(x)); }}
            check :: () -> bool {{ v: V; return v * 10 == 2 && width(10) == 2; }}
            #assert check();"
        ));
    }
}

/// `call` is an error with `a` and `b` as the parameters of two overloads of `pick`, in either
/// order. `declarations` come before them.
fn tied(declarations: &str, a: &str, b: &str, call: &str) {
    for [first, second] in [[a, b], [b, a]] {
        ambiguous(&format!(
            "{declarations}
            pick :: ({first}) {{}}
            pick :: ({second}) {{}}
            main :: () {{ {call}; }}"
        ));
    }
}

#[test]
fn overloads_that_hold_a_literal_equally_tightly_are_ambiguous() {
    tied("", "x: s32", "x: u32", "pick(10)");
    tied("", "x: u16, y: u64", "x: u64, y: u16", "pick(10, 10)");
    tied("", "x: s8", "x: s16", "pick(0xff)");
    tied(
        "E :: enum u8 { A; } F :: enum u32 { B; }",
        "x: E",
        "x: F",
        "pick(0)",
    );
    tied("D :: #type,distinct u16;", "x: D", "x: u64", "pick(10)");
    tied("D :: #type,distinct u64;", "x: D", "x: u16", "pick(10)");
}

#[test]
fn overloads_that_take_a_typed_argument_equally_well_are_ambiguous() {
    tied("v: u32;", "x: u64", "x: s64", "pick(v)");
    tied("v: u8;", "x: u16", "x: u32", "pick(v)");
    tied(
        "v: s32; w: u32;",
        "x: s64, y: u32",
        "x: s32, y: u64",
        "pick(v, w)",
    );
    tied(
        "N :: #run -> u8 { return 10; };",
        "x: u16",
        "x: u32",
        "pick(N)",
    );
    tied(
        "N :: #run -> u32 { return 10; };",
        "x: u8",
        "x: u16",
        "pick(N)",
    );
}

#[test]
fn the_error_says_how_to_cast_the_argument() {
    let message = outcome(
        "pick :: (x: s32) {}
        pick :: (x: u32) {}
        main :: () { pick(10); }",
    )
    .expect_err("ambiguous");

    assert!(
        message.contains("`cast(s32) 10` or `cast(u32) 10`"),
        "{message}"
    );
    accepts(
        "pick :: (x: s32) -> int { return 1; }
        pick :: (x: u32) -> int { return 2; }
        check :: () -> bool { return pick(cast(s32) 10) == 1 && pick(cast(u32) 10) == 2; }
        #assert check();",
    );
}

#[test]
fn a_computed_integer_goes_to_the_parameter_its_type_converts_to() {
    let n = "N :: #run -> u32 { return 10; };\n";

    for (want, other) in [
        ("u32", "u64"),
        ("u32", "s64"),
        ("u64", "u16"),
        ("s64", "u8"),
        ("u64", "s32"),
    ] {
        let chosen = format!("pick :: (x: {want}) -> int {{ return 1; }}\n");
        let passed = format!("pick :: (x: {other}) -> int {{ return 2; }}\n");

        for overloads in [format!("{chosen}{passed}"), format!("{passed}{chosen}")] {
            accepts(&format!("{n}{overloads}#assert(pick(N) == 1);"));
        }
    }

    // It still converts like a literal where no candidate takes its type.
    accepts(&format!(
        "{n}take :: (x: u8) {{}} main :: () {{ take(N); x: u16 = N; }}"
    ));
}

#[test]
fn a_procedure_of_an_inner_scope_is_nearer_than_an_outer_one() {
    accepts(
        "take :: (x: s32) -> s32 { return 1; }
        check :: () -> bool {
            take :: (x: u32) -> s32 { return 2; }
            return take(10) == 2;
        }
        #assert check();",
    );
}

#[test]
fn an_auto_cast_of_a_number_rules_out_a_struct_parameter() {
    // Cites: [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 1:43:33]
    for overloads in [["x: u64", "x: V"], ["x: V", "x: u64"]] {
        let [a, b] = overloads;

        accepts(&format!(
            "V :: struct {{ a, b: u64; }}
            pick :: ({a}) -> int {{ return size_of(type_of(x)); }}
            pick :: ({b}) -> int {{ return size_of(type_of(x)); }}
            check :: () -> bool {{ n: s32 = 3; return pick(xx n) == 8; }}
            #assert check();"
        ));
    }
}

#[test]
fn an_ifx_without_a_then_value_is_typed_by_its_condition() {
    for overloads in [["x: string", "x: u8"], ["x: u8", "x: string"]] {
        let [a, b] = overloads;

        accepts(&format!(
            "pick :: ({a}) -> int {{ return size_of(type_of(x)); }}
            pick :: ({b}) -> int {{ return size_of(type_of(x)); }}
            check :: () -> bool {{ s := \"a\"; return pick(ifx s) == size_of(string); }}
            #assert check();"
        ));
    }
}

/// `call` goes to the overload of `pick` that takes `want`, not `other`, in either order.
fn goes_to(want: &str, other: &str, call: &str) {
    let chosen = format!("pick :: {want} {{ return 1; }}\n");
    let passed = format!("pick :: {other} {{ return 2; }}\n");

    for overloads in [format!("{chosen}{passed}"), format!("{passed}{chosen}")] {
        accepts(&format!(
            "{overloads}
            check :: () -> bool {{
                f: float32 = 1; d: float64 = 1; n: s32 = 1; b: u8 = 1; w: u32 = 1;
                return {call} == 1;
            }}
            #assert check();"
        ));
    }
}

#[test]
fn an_auto_cast_argument_ranks_by_the_type_it_casts_from() {
    // Cites: [@jblow-stream-2021-11-22-if-jackass-pqn48jobcum, 0:54:01]
    goes_to("(x: float32) -> int", "(x: float64) -> int", "pick(xx f)");
    goes_to("(x: float64) -> int", "(x: float32) -> int", "pick(xx d)");
    goes_to("(x: float32) -> int", "(x: s64) -> int", "pick(xx f)");
    goes_to("(x: s64) -> int", "(x: float32) -> int", "pick(xx n)");
    // Converting implicitly beats needing the cast.
    goes_to("(x: u64) -> int", "(x: u16) -> int", "pick(xx w)");
    // A literal goes to the tightest fit with or without `xx`.
    goes_to("(x: u16) -> int", "(x: u64) -> int", "pick(xx 10)");
}

#[test]
fn an_auto_cast_integer_prefers_float32_to_float64() {
    // Cites: [@anna-cherno/raylib-platformer, source/draw.jai:43]
    goes_to(
        "(y: float32, x: float32) -> int",
        "(y: float64, x: float64) -> int",
        "pick(xx n, xx -n)",
    );
}

#[test]
fn an_auto_cast_that_fits_two_overloads_alike_is_ambiguous() {
    tied("v: u8;", "x: u16", "x: u32", "pick(xx v)");
    tied("v: float;", "x: s32", "x: s64", "pick(xx v)");

    let message = outcome(
        "v: float;
        pick :: (x: s32) {}
        pick :: (x: s64) {}
        main :: () { pick(xx v); }",
    )
    .expect_err("ambiguous");

    assert!(
        message.contains("`cast(s32) v` or `cast(s64) v`"),
        "{message}"
    );
}

#[test]
fn a_parameter_that_takes_the_value_is_nearer_than_code() {
    // Cites: [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:27:03]
    let code = "(body: Code) -> int #expand";

    for (want, call) in [
        ("(x: int) -> int", "pick(2)"),
        ("(x: s64) -> int", "pick(n)"),
        ("(x: float) -> int", "pick(f * 2)"),
        ("(x: () -> ()) -> int", "pick(() {})"),
    ] {
        goes_to(want, code, call);
    }

    // What the parameter cannot take goes to `Code`.
    for call in ["pick(\"text\")", "pick(#code n)", "pick(only_in_the_macro)"] {
        goes_to(code, "(x: int) -> int", call);
    }
}

#[test]
fn an_enum_literal_rules_out_an_enum_without_that_member() {
    let enums = "
A :: enum { CELL; HERO; BOTH; }
B :: enum_flags { SMOKE; FIRE; BOTH; }
take :: (a: A, count := 0) -> s32 { return 1; }
take :: (b: B, count := 0) -> s32 { return 2; }
";

    accepts(&format!(
        "{enums} hero :: #run take(.HERO); fire :: #run take(.FIRE, 3);
         flags :: #run take(.SMOKE | .FIRE);
         #assert(hero == 1); #assert(fire == 2); #assert(flags == 2);"
    ));
    ambiguous(&format!("{enums} main :: () {{ take(.BOTH); }}"));

    let neither = format!("{enums} main :: () {{ take(.NEITHER); }}");
    let message = outcome(&neither).expect_err(&neither);

    assert!(
        message.contains("no overload of `take` matches"),
        "{message}"
    );
}
