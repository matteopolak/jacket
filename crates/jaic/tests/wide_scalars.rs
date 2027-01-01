//! `s128`, `u128`, `float128` and `float16`: folded constants, `#run` and interpreted code agree
//! (`tests/compiler/semantics/wide-scalars.jai`,
//! `tests/compiler/semantics/float128-constants.jai`).
use jaic::sema::ProgramSource;
use test_support::compiler::bare_compiler as compiler;

const SOURCE: &str = include_str!("../../../tests/compiler/semantics/wide-scalars.jai");
const CONSTANTS: &str = include_str!("../../../tests/compiler/semantics/float128-constants.jai");

fn compiles(source: &str) {
    let mut c = compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }
}

fn rejected(source: &str) -> String {
    let mut c = compiler();

    c.compile_sources(&[ProgramSource::String(source.into())])
        .expect_err("the program is rejected")
        .message
}

#[test]
fn wide_scalars_fold_run_and_interpret_alike() {
    compiles(&format!(
        "{SOURCE}\n#assert(check() == 0);\nmain :: () {{}}"
    ));
}

#[test]
fn a_constant_divisor_that_is_zero_in_every_format_is_an_error_for_every_float_type() {
    let mut sources: Vec<String> = ["float16", "float32", "float64", "float128"]
        .iter()
        .flat_map(|ty| {
            [
                format!("x: {ty} = 1.0 / 0.0;"),
                format!("x: {ty} = 1.0 / (0.1 - 0.1);"),
                format!("ONE: {ty} : 1; x := ONE / 0.0;"),
                format!("ONE: {ty} : 1; ZERO: {ty} : 0; x := ONE / ZERO;"),
            ]
        })
        .collect();

    sources.push("x := 1.0 / -0.0;".into());

    for body in sources {
        let message = rejected(&format!("main :: () {{ {body} }}"));

        assert!(message.contains("division by zero"), "{body}: {message}");
    }
}

#[test]
fn a_float16_or_float128_constant_has_its_type_however_it_was_given() {
    // `float32` is 100000.0 and `float16` cannot hold it, so a `float16` that is not converted
    // to its declared type drags the sum to infinity.
    let module = "#module_parameters(M16: float16 = 0.5, M128: float128 = 0.5);
        #assert(type_of(M16 + S) == float32 && M16 + S == 100000.5);
        #assert(type_of(M128 + S) == float128 && M128 + S == 100000.5);
        S: float32 : 100000.0;";

    for import in ["DONE", "DONE(M16 = 0.5, M128 = 0.5)"] {
        compiles(&format!(
            "S: float32 : 100000.0;
             checks :: ($H: float16, $Q: float128) #expand {{
                 #assert(type_of(H + S) == float32 && H + S == 100000.5);
                 #assert(type_of(Q + S) == float128 && Q + S == 100000.5);
             }}
             D16: float16 : 0.5;
             D128: float128 : 0.5;
             I128: float128 : 2;
             #assert(type_of(D16 + S) == float32 && D16 + S == 100000.5);
             #assert(type_of(D128 + S) == float128 && D128 + S == 100000.5);
             #assert(type_of(I128 + S) == float128 && I128 + S == 100002);
             baked :: ($H: float16, $Q: float128) {{ checks(H, Q); }}
             defaulted :: ($H: float16 = 0.5, $Q: float128 = 0.5) {{ checks(H, Q); }}
             arguments :: (h: float16 = 0.5, q: float128 = 0.5) {{ assert_types(h, q); }}
             assert_types :: (h: float16, q: float128) {{}}
             P :: struct(H: float16, Q: float128) {{
                 #assert(type_of(H + S) == float32 && H + S == 100000.5);
                 #assert(type_of(Q + S) == float128 && Q + S == 100000.5);
             }}
             R :: struct(H: float16 = 0.5, Q: float128 = 0.5) {{
                 #assert(type_of(H + S) == float32 && H + S == 100000.5);
                 #assert(type_of(Q + S) == float128 && Q + S == 100000.5);
             }}
             main :: () {{
                 baked(0.5, 0.5);
                 baked(D16, D128);
                 copy :: #bake_arguments baked(H = 0.5, Q = 0.5);
                 copy();
                 defaulted();
                 arguments();
                 p: P(0.5, 0.5);
                 r: R;
             }}
             #import,string #string DONE
{module}
DONE{};",
            import.trim_start_matches("DONE")
        ));
    }
}

#[test]
fn a_constant_parameter_with_a_float64_type_widens_from_float64() {
    compiles(
        "TENTH: float64 : 0.1;
         WIDENED :: cast(float128) TENTH;
         declared :: (x: float64) #expand {
             #assert(cast(float128) x == WIDENED);
         }
         defaulted :: (x: float64 = 0.1) #expand {
             #assert(cast(float128) x == WIDENED);
         }
         baked :: ($x: float64) {
             #assert(cast(float128) x == WIDENED);
         }
         main :: () {
             declared(0.1);
             defaulted();
             baked(0.1);
         }",
    );
}

#[test]
fn an_untyped_float_constant_keeps_float128_digits() {
    compiles(&format!(
        "{CONSTANTS}\n#assert(check() == 0);\nmain :: () {{}}"
    ));
}

#[test]
fn an_imported_float_constant_keeps_float128_digits() {
    compiles(
        "#import,string \"C :: 0.1;\";
        high :: (x: float128) -> u64 { return (cast(*u64) *x)[0]; }
        #assert(high(C) == 0x9999_9999_9999_999a);
        main :: () {}",
    );
    compiles(
        "#import,string \"#module_parameters(X: float128 = 0.1, Y := 0.1);
        low :: (x: float128) -> u64 { return (cast(*u64) *x)[0]; }
        #assert(low(X) == 0x9999_9999_9999_999a);\"(X = 0.1 * 1);
        main :: () {}",
    );
}

#[test]
fn a_negative_constant_does_not_fit_u128() {
    let message = rejected("main :: () { x: u128 = -1; }");

    assert!(message.contains("does not fit in u128"), "{message}");
}

#[test]
fn a_u128_cannot_be_negated() {
    let message = rejected("f :: (x: u128) -> u128 { return -x; } main :: () {}");

    assert!(message.contains("signed"), "{message}");
}

#[test]
fn s64_does_not_convert_to_u128_implicitly() {
    let message = rejected("f :: (x: s64) -> u128 { return x; } main :: () {}");

    assert!(message.contains("u128"), "{message}");
}

#[test]
fn integers_widen_into_s128_and_floats_into_float128() {
    compiles(
        "f :: (a: s64, b: u64, c: s8) -> s128 { x: s128 = a; return x + b + c; }
        g :: (a: u32, b: u64) -> u128 { return a + b; }
        h :: (a: float64, b: s64, c: float32) -> float128 { return a + b + c; }
        #assert(f(-1, 2, -3) == -2);
        #assert(g(1, 2) == 3);
        #assert(h(0.5, 2, 0.25) == 2.75);
        main :: () {}",
    );
}

#[test]
fn an_s64_overload_wins_over_an_s128_one_for_a_literal() {
    compiles(
        "f :: (x: s64) -> s64 { return 1; }
        f :: (x: s128) -> s64 { return 2; }
        #assert(f(5) == 1);
        main :: () {}",
    );
}

#[test]
fn float128_needs_a_cast_to_become_float64() {
    let message = rejected("f :: (x: float128) -> float64 { return x; } main :: () {}");

    assert!(message.contains("float128"), "{message}");
}

#[test]
fn a_constant_division_by_zero_is_an_error() {
    let message = rejected("X : s128 : 1; Y :: X / 0;");

    assert!(message.contains("division by zero"), "{message}");
}

#[test]
fn float16_widens_implicitly_and_narrows_only_by_cast() {
    compiles(
        "f :: (h: float16) -> float32 { return h; }
        g :: (h: float16) -> float128 { return h; }
        k :: (x: float32, h: float16) -> float32 { return x + h; }
        n :: (x: float64) -> float16 { return cast(float16) x; }
        #assert(f(0.5) == 0.5 && g(0.25) == 0.25 && k(1, 0.5) == 1.5);
        #assert(n(1.0 / 3.0) == cast(float16) (1.0 / 3.0));
        main :: () {}",
    );

    let message = rejected("f :: (x: float32) -> float16 { return x; } main :: () {}");

    assert!(message.contains("float16"), "{message}");

    let message = rejected("f :: (x: s32) -> float16 { return x; } main :: () {}");

    assert!(message.contains("float16"), "{message}");
}

#[test]
fn cast_force_reads_a_float16_as_its_bits() {
    compiles(
        "bits :: (h: float16) -> u16 { return cast,force(u16) h; }
        half :: (b: u16) -> float16 { return cast,force(float16) b; }
        ONE :: cast,force(u16) cast(float16) 1;
        #assert(ONE == 0x3c00 && bits(-2) == 0xc000);
        #assert(half(0x3555) == cast(float16) (1.0 / 3.0));
        main :: () {}",
    );
}

#[test]
fn a_float16_cannot_cross_the_c_abi_by_value() {
    let message = rejected(
        "f :: (h: float16) -> float16 #foreign libc \"half\";
        libc :: #system_library \"libc\";
        main :: () { f(1); }",
    );

    assert!(message.contains("float16"), "{message}");
}

/// A float kept in memory is stored in the target's byte order: its most significant byte
/// first on a big-endian CPU, as native `fp128` and `half` code and `Runtime_Support`'s
/// soft numbers read it.
#[test]
fn wide_float_constants_are_stored_in_the_targets_byte_order() {
    use jaic::target::TargetCpu;
    use test_support::compiler::compile_for_cpu;

    let source = "one: float128 = 1;
        half_one: float16 = 1;
        C :: 0.1;
        tenth: float128 = C;
        from_bits: float16 = cast,force(float16) cast(u16) 0x3555;
        main :: () {}";

    for (cpu, big) in [(TargetCpu::PowerPc64, true), (TargetCpu::X64, false)] {
        let (c, result) = compile_for_cpu(cpu, source);

        if let Err(error) = result {
            panic!("{}", error.render(&c.src.sources));
        }

        let init = |name: &str| {
            let global = c.out.program.globals.iter().find(|g| g.name == name);
            let mut bytes = global
                .unwrap_or_else(|| panic!("no global `{name}`"))
                .init
                .clone();

            if big {
                bytes.reverse();
            }

            bytes
        };
        let mut one = vec![0; 14];

        one.extend([0xff, 0x3f]);
        assert_eq!(init("one"), one, "{cpu:?}");
        assert_eq!(init("half_one"), [0x00, 0x3c], "{cpu:?}");
        let tenth = 0x3ffb_9999_9999_9999_9999_9999_9999_999a_u128;

        assert_eq!(init("tenth"), tenth.to_le_bytes(), "{cpu:?}");
        assert_eq!(init("from_bits"), [0x55, 0x35], "{cpu:?}");
    }
}

#[test]
fn a_constant_too_large_or_small_for_float16_needs_a_cast() {
    for constant in ["100000.0", "-100000.0", "1.0e39", "100000", "1.0e-9"] {
        for source in [
            format!("main :: () {{ x: float16 = {constant}; }}"),
            format!("X :: {constant}; main :: () {{ x: float16 = X; }}"),
            format!("f :: (h: float16) {{}} main :: () {{ f({constant}); }}"),
            format!("main :: () {{ h: float16 = 0.5; x := h * {constant}; }}"),
            format!("H: float16: 0.5; X :: H * {constant}; main :: () {{ x := X; }}"),
        ] {
            let message = rejected(&source);

            assert!(
                message.contains("does not fit in float16"),
                "{source}: {message}"
            );
        }
    }

    compiles(
        "main :: () {}
         #assert(cast(float16) 65504.0 == 0h7BFF);
         #assert(cast(float16) 100000.0 == 0h7C00);
         #assert(cast(float16) 100000 == 0h7C00);
         a: float16: 65504.0;
         b: float16: -65504;
         c: float16: 0.0;
         d: float16: 0.1234567891;
         e: float16: 0.00001;",
    );
}

#[test]
fn a_wider_bit_pattern_needs_a_cast_to_become_float16() {
    for (bits, name) in [
        ("0h3F80_0000", "float32"),
        ("0h3FF0_0000_0000_0000", "float64"),
    ] {
        for source in [
            format!("main :: () {{ x: float16 = {bits}; }}"),
            format!("main :: () {{ h: float16 = 0.5; x := h * {bits}; }}"),
        ] {
            let message = rejected(&source);

            assert!(message.contains(name), "{source}: {message}");
        }
    }

    compiles("main :: () {} a: float16: 0h3C00; b :: cast(float16) 0h3F80_0000; #assert(a == b);");
}

#[test]
fn a_float16_constant_beside_a_wider_float_constant_takes_the_wider_type() {
    compiles(
        "main :: () {}
         H: float16: 0.5;
         S: float32: 100000.0;
         D: float64: 100000.0;
         Q: float128: 100000.0;
         #assert(type_of(H + S) == float32 && H + S == 100000.5);
         #assert(type_of(S + H) == float32 && S + H == 100000.5);
         #assert(type_of(H + D) == float64 && H + D == 100000.5);
         #assert(type_of(D - H) == float64 && D - H == 99999.5);
         #assert(type_of(H + Q) == float128 && H + Q == 100000.5);
         #assert(type_of(Q + H) == float128 && Q + H == 100000.5);
         #assert(H < S && S > H);
         #assert(type_of(H + H) == float16);",
    );
}
