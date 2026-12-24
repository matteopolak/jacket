//! Messages for errors in operators, calls, intrinsics, conversions and procedure declarations:
//! each test pins the whole rendering (headline, snippet, notes and help) of one diagnostic code.
//! See `crates/jaic-syntax/src/diagnostics.rs`.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::target::TargetCpu;
use test_support::compiler::{compile_for_cpu, compile_source};

/// The plain rendering of the error `source` fails with (for `cpu`, when given).
#[track_caller]
fn rendered(source: &str, cpu: Option<TargetCpu>) -> String {
    let (c, result) = match cpu {
        Some(cpu) => compile_for_cpu(cpu, source),
        None => compile_source(source),
    };

    match result {
        Ok(()) => panic!("expected an error in:\n{source}"),
        Err(error) => error.render(&c.src.sources),
    }
}

#[test]
fn binary_arithmetic_operator() {
    let source = r"main :: () { x: int; p := *x; q := p & p; }
";
    let expected = r"<added string 1>:1:36: error[binary-arithmetic-operator]: operator `&` is not defined for `*s64`
    main :: () { x: int; p := *x; q := p & p; }
                                       ^^^^^
help: a pointer takes `+` and `-` with an integer; to compute on the address, cast it to an integer first
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn binary_arrays_cannot_compared() {
    let source = r"main :: () { a: [3]int; b: [3]int; c := a == b; }
";
    let expected = r"<added string 1>:1:41: error[binary-arrays-cannot-compared]: arrays cannot be compared with `==`
    main :: () { a: [3]int; b: [3]int; c := a == b; }
                                            ^^^^^^
<added string 1>:1:41: note: the compared type is `[3] s64`
    main :: () { a: [3]int; b: [3]int; c := a == b; }
                                            ^^^^^^
help: compare the lengths and elements in a loop
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn binary_division_zero_constant() {
    let source = r"main :: () { a := 1 / 0; }
";
    let expected = r"<added string 1>:1:23: error[binary-division-zero-constant]: division by zero in a constant expression
    main :: () { a := 1 / 0; }
                          ^
help: use a divisor other than zero, or test the divisor before dividing
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn binary_division_zero_constant_float() {
    let source = r"main :: () { a := 1.0 / 0.0; }
";
    let expected = r"<added string 1>:1:25: error[binary-division-zero-constant]: division by zero in a constant expression
    main :: () { a := 1.0 / 0.0; }
                            ^^^
help: use a divisor other than zero, or test the divisor before dividing
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn binary_signedness_mismatch_constant() {
    let source = r"main :: () { x: u64 = 5; y := x + -1; }
";
    let expected = r"<added string 1>:1:35: error[binary-signedness-mismatch-constant]: the constant -1 is negative and does not fit in `u64`
    main :: () { x: u64 = 5; y := x + -1; }
                                      ^^
help: `u64` is unsigned: use a non-negative constant, or cast the other operand to a signed type
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn binary_strings_only_compared() {
    let source = r#"main :: () { a := "a" < "b"; }
"#;
    let expected = r#"<added string 1>:1:19: error[binary-strings-only-compared]: strings can only be compared with `==` and `!=`
    main :: () { a := "a" < "b"; }
                      ^^^^^^^^^
help: to order two strings, compare their bytes in a loop
"#;

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_atomic_operation() {
    let source = r"atomic_load :: (p: *string) -> string #intrinsic;
main :: () { s: string; atomic_load(*s); }
";
    let expected = r"<added string 1>:2:25: error[call-atomic-operation]: an atomic scalar must be an integer, enum, bool, float, pointer or procedure of 1, 2, 4 or 8 bytes
    main :: () { s: string; atomic_load(*s); }
                            ^^^^^^^^^^^^^^^
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_builtin_needs_argument() {
    let source = r"main :: () { x := size_of(); }
";
    let expected = r"<added string 1>:1:19: error[call-builtin-needs-argument]: `size_of` needs an argument
    main :: () { x := size_of(); }
                      ^^^^^^^^^
help: pass the type or expression to inspect: `size_of(x)`
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_cannot_type() {
    let source = r"main :: () { x := int(5); }
";
    let expected = r"<added string 1>:1:19: error[call-cannot-type]: cannot call the type `s64`
    main :: () { x := int(5); }
                      ^^^^^^
help: to convert a value to `s64`, write `cast(s64) 5`
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_context_arguments() {
    let source = r"g :: () {}
f :: () #c_call { g(,, allocator = context.allocator); }
main :: () { }
";
    let expected = r"<added string 1>:2:19: error[call-context-arguments]: `,,` context arguments need a context, and `#c_call` code has none
    f :: () #c_call { g(,, allocator = context.allocator); }
                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
help: leave out the `,,` arguments, or call from code that has a context
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_context_no_member() {
    let source = r"g :: () {}
main :: () { g(,, nothing = 1); }
";
    let expected = r"<added string 1>:2:29: error[call-context-no-member]: `Context` has no member `nothing`
    main :: () { g(,, nothing = 1); }
                                ^
help: add a member with `#add_context`, or check the name
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_floating_intrinsic_signature() {
    let source = r"sqrt :: (x: int) -> int #intrinsic;
main :: () { sqrt(1); }
";
    let expected = r"<added string 1>:2:14: error[call-floating-intrinsic-signature]: floating intrinsic signature requires one float32/float64 argument and the same result type
    main :: () { sqrt(1); }
                 ^^^^^^^
help: declare it as `sqrt :: (x: float64) -> float64 #intrinsic;`
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_intrinsic_width() {
    let source = r"byte_lookup :: (a: int, b: int) -> int #intrinsic;
main :: () { n := 8; byte_lookup(1, n); }
";
    let expected = r"<added string 1>:2:37: error[call-intrinsic-width]: the `width` of `byte_lookup` must be a compile-time constant 16, 32 or 64
    main :: () { n := 8; byte_lookup(1, n); }
                                        ^
help: write the width as a literal: `16`, `32` or `64`
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_macro_expansion_too() {
    let source = r"m :: () #expand { m(); }
main :: () { m(); }
";
    let expected = r"<added string 1>:2:14: error[call-macro-expansion-too]: macro expansion is too deeply nested
    main :: () { m(); }
                 ^^^
<added string 1>:1:19: note: in the expansion of `m`
    m :: () #expand { m(); }
                      ^^^
help: a macro that expands itself needs a condition that stops it, such as an `#if` on a constant
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_macro_expansion_too_names_each_macro_of_a_cycle_once() {
    let source = r"a :: () #expand { b(); }
b :: () #expand { a(); }
main :: () { a(); }
";
    let expected = r"<added string 1>:3:14: error[call-macro-expansion-too]: macro expansion is too deeply nested
    main :: () { a(); }
                 ^^^
<added string 1>:1:19: note: in the expansion of `a`
    a :: () #expand { b(); }
                      ^^^
<added string 1>:2:19: note: in the expansion of `b`
    b :: () #expand { a(); }
                      ^^^
help: a macro that expands itself needs a condition that stops it, such as an `#if` on a constant
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_named_arguments() {
    let source = r"main :: () { a: [1](int) -> (); a[0](x = 1); }
";
    let expected = r"<added string 1>:1:33: error[call-named-arguments]: this procedure value does not name its parameters, so arguments cannot be named
    main :: () { a: [1](int) -> (); a[0](x = 1); }
                                    ^^^^^^^^^^^
help: pass the arguments by position
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_no_parameter_named() {
    let source = r"main :: () { g := (a: int) {}; h : (int) = g; h(a = 1); }
";
    let expected = r"<added string 1>:1:53: error[call-no-parameter-named]: no parameter named `a`
    main :: () { g := (a: int) {}; h : (int) = g; h(a = 1); }
                                                        ^
help: this procedure has no named parameters
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_parameter_given_twice() {
    let source = r"main :: () { g := (a: int) {}; g(1, a = 2); }
";
    let expected = r"<added string 1>:1:41: error[call-parameter-given-twice]: parameter `a` given twice
    main :: () { g := (a: int) {}; g(1, a = 2); }
                                            ^
help: remove one of the two arguments
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_offset_takes_type() {
    let source = r"main :: () { x := offset_of(5); }
";
    let expected = r#"<added string 1>:1:29: error[call-offset-takes-type]: `offset_of` takes `(Type, "member")` or `Type.member`
    main :: () { x := offset_of(5); }
                                ^
"#;

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_procedure_needs_expression() {
    let source = r"main :: () { x := #procedure_of_call 5; }
";
    let expected = r"<added string 1>:1:38: error[call-procedure-needs-expression]: `#procedure_of_call` needs a call expression
    main :: () { x := #procedure_of_call 5; }
                                         ^
help: write the call after the directive: `#procedure_of_call f(1)`
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_procedure_needs_procedure() {
    let source = r"main :: () { y := 3; x := #procedure_of_call y(1); }
";
    let expected = r"<added string 1>:1:46: error[call-procedure-needs-procedure]: `#procedure_of_call` needs a call to a procedure
    main :: () { y := 3; x := #procedure_of_call y(1); }
                                                 ^
help: it names the procedure a call would run, so the callee cannot be a variable
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn a_rejected_polymorphic_overload_says_why() {
    let source = r"f :: (a: int) {}
f :: (data: *$T, count: int) {}
main :: () { x: int; f(x, 1); }
";
    let expected = r"<added string 1>:3:22: error[call-no-overload-matches-arguments]: no overload of `f` matches these arguments among 2 overloads
    main :: () { x: int; f(x, 1); }
                         ^^^^^^^
<added string 1>:1:1: note: this overload takes at most 1 argument, one fewer than the 2 given
    f :: (a: int) {}
    ^
<added string 1>:2:1: note: this overload does not take them: expected a pointer, found s64
    f :: (data: *$T, count: int) {}
    ^
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_no_procedure_matches() {
    let source = r#"f :: (a: int) {}
main :: () { x := #procedure_of_call f("s"); }
"#;
    let expected = r#"<added string 1>:2:38: error[call-no-procedure-matches]: no procedure matches the arguments of this call
    main :: () { x := #procedure_of_call f("s"); }
                                         ^^^^^^
<added string 1>:1:6: note: this one does not accept them
    f :: (a: int) {}
         ^^^^^^^^^^^
"#;

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_procedure_matches_possible() {
    let source = r"f :: (a: $T) {}
f :: (a: $U) {}
main :: () { f(1); }
";
    let expected = r"<added string 1>:3:14: error[call-procedure-matches-possible]: Procedure call matches 2 possible overloads: `f` is ambiguous for these arguments.
    main :: () { f(1); }
                 ^^^^
<added string 1>:1:6: note: this overload matches
    f :: (a: $T) {}
         ^^^^^^^^^^
<added string 1>:2:6: note: this overload matches
    f :: (a: $U) {}
         ^^^^^^^^^^
help: make one overload more specific than the others, or rename one of them
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_procedure_matches_possible_names_the_literal_types_that_would_choose() {
    let source = r"f :: (n: int, x: [] u8) {}
f :: (n: int, x: string) {}
main :: () { p: *u8; f(1, .{4, p}); }
";
    let help = "help: write the literal's type to choose one: `([] u8).{...}` or `string.{...}`\n";

    assert!(
        rendered(source, None).ends_with(help),
        "{}",
        rendered(source, None)
    );
}

#[test]
fn call_procedure_matches_possible_names_element_and_enum_types_for_literals() {
    let arrays = r"f :: (x: [] u8) {}
f :: (x: [] u16) {}
main :: () { f(.[1, 2]); }
";
    let members = r"A :: enum { ONE; }
B :: enum { ONE; }
f :: (x: A) {}
f :: (x: B) {}
main :: () { f(.ONE); }
";

    let help = "help: write the literal's type to choose one: `u8.[...]` or `u16.[...]`\n";

    assert!(
        rendered(arrays, None).ends_with(help),
        "{}",
        rendered(arrays, None)
    );
    let help = "help: write the literal's type to choose one: `A.ONE` or `B.ONE`\n";

    assert!(
        rendered(members, None).ends_with(help),
        "{}",
        rendered(members, None)
    );
}

#[test]
fn call_register_operands_need_explicit() {
    let source = r"m :: (r: __reg = 1) #expand {}
main :: () { m(); }
";
    let expected = r"<added string 1>:1:7: error[call-register-operands-need-explicit]: register operands need an explicit argument
    m :: (r: __reg = 1) #expand {}
          ^^^^^^^^^^^^
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_requires_no_arguments() {
    let source = r"get_cpu_cycle_count :: (x: int) -> u64 #intrinsic;
main :: () { get_cpu_cycle_count(1); }
";
    let expected = r"<added string 1>:2:14: error[call-requires-no-arguments]: get_cpu_cycle_count requires no arguments and one 64-bit integer result
    main :: () { get_cpu_cycle_count(1); }
                 ^^^^^^^^^^^^^^^^^^^^^^
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_wide_multiply_signature() {
    let source = r"multiply_64bits_with_overflow :: (a: u64, b: u64) -> u64 #intrinsic;
main :: () { multiply_64bits_with_overflow(1, 2); }
";
    let expected = r"<added string 1>:2:14: error[call-wide-multiply-signature]: a wide multiply intrinsic takes two 64-bit integers and returns the high and low halves
    main :: () { multiply_64bits_with_overflow(1, 2); }
                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_type_cannot_operand() {
    let source = r"E :: enum { x; y; }
operator + :: (a: E, b: E) -> int { return 0; }
main :: () { v := int + .x; }
";
    let expected = r"<added string 1>:3:19: error[call-type-cannot-operand]: a type cannot be an operand of an overloaded operator
    main :: () { v := int + .x; }
                      ^^^^^^^^
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn cannot_infer_type_2() {
    let source = r"main :: () { x: int = .foo; }
";
    let expected = r"<added string 1>:1:24: error[cannot-infer-type-2]: cannot infer `.foo` for type s64
    main :: () { x: int = .foo; }
                           ^^^
help: only an enum or struct type has members to look `.foo` up in: write `Type.foo` with the type that declares it
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn cannot_use_using() {
    let source = r"main :: () { using main; }
";
    let expected = r"<added string 1>:1:20: error[cannot-use-using]: cannot use `using` on a procedure
    main :: () { using main; }
                       ^^^^
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn convert_cannot_cast() {
    let source = r"S :: struct { a: int; }
main :: () { s: S; x := cast(int) s; }
";
    let expected = r"<added string 1>:2:25: error[convert-cannot-cast]: cannot cast S to s64
    main :: () { s: S; x := cast(int) s; }
                            ^^^^^^^^^^^
help: S holds several values: cast one of its members to s64 instead
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn convert_no_overload_matches() {
    let source = r"f :: (a: int) {}
f :: (a: float) {}
main :: () { p: (string) -> () = f; }
";
    let expected = r"<added string 1>:3:34: error[convert-no-overload-matches]: no overload matches the procedure type `(string)`
    main :: () { p: (string) -> () = f; }
                                     ^
<added string 1>:1:6: note: this one is `(s64)`
    f :: (a: int) {}
         ^^^^^^^^^^^
<added string 1>:2:6: note: this one is `(float32)`
    f :: (a: float) {}
         ^^^^^^^^^^^^^
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn proc_c_variadic_parameter() {
    let source = r"f :: (a: int, b: ..int, c: int) #foreign libc;
main :: () {}
";
    let expected = r"<added string 1>:1:15: error[proc-c-variadic-parameter]: a C variadic parameter must be the last runtime parameter
    f :: (a: int, b: ..int, c: int) #foreign libc;
                  ^^^^^^^^
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn proc_macro() {
    let source = r"m :: () #expand {}
main :: () { p := m; }
";
    let expected = r"<added string 1>:2:14: error[proc-macro]: macro `m` cannot be used as a procedure value
    main :: () { p := m; }
                 ^^^^^^
help: a macro is expanded where it is called: call it, or call it inside a procedure
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn proc_not_library() {
    let source = r"x :: 5;
f :: () #foreign x;
main :: () { f(); }
";
    let expected = r#"<added string 1>:2:18: error[proc-not-library]: `x` is not a library
    f :: () #foreign x;
                     ^
help: `#foreign` names a library declared with `name :: #library "...";`
"#;

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn proc_polymorphic_procedure() {
    let source = r"f :: (a: $T) {}
main :: () { p := f; }
";
    let expected = r"<added string 1>:2:14: error[proc-polymorphic-procedure]: polymorphic procedure `f` needs arguments to determine its types
    main :: () { p := f; }
                 ^^^^^^
help: call it with arguments, or name the types it takes: `f(int)`
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn proc_signature_depends_itself() {
    let source = r"f :: (a: type_of(f)) {}
main :: () {}
";
    let expected = r"<added string 1>:1:6: error[proc-signature-depends-itself]: signature of `f` depends on itself
    f :: (a: type_of(f)) {}
         ^^^^^^^^^^^^^^^^^^
help: a parameter or result type cannot be computed from the procedure being declared
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn type_no_member() {
    let source = r"main :: () { x: int; p := *x; q := *p; r := *q; r.foo; }
";
    let expected = r"<added string 1>:1:51: error[type-no-member]: type `**s64` has no member `foo`
    main :: () { x: int; p := *x; q := *p; r := *q; r.foo; }
                                                      ^^^
help: this is a pointer to a pointer: dereference it once with `.*` first
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn value_type() {
    let source = r"S :: struct { a: int; }
main :: () { s: S; if s {} }
";
    let expected = r"<added string 1>:2:23: error[value-type]: a value of type S cannot be used as a condition
    main :: () { s: S; if s {} }
                          ^
help: a condition is a bool, a number, a pointer, a string or an array: test or compare a member instead
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn unsupported_operation_bit_complement() {
    let source = r"main :: () { s := 1.5; t := ~s; }
";
    let expected = r"<added string 1>:1:29: error[unsupported-operation]: cannot bit-complement float32
    main :: () { s := 1.5; t := ~s; }
                                ^^
";

    assert_eq!(rendered(source, None), expected);
}

#[test]
fn call_no_architectural_cycle() {
    let source = r"main :: () { t := get_cpu_cycle_count(); }
get_cpu_cycle_count :: () -> u64 #intrinsic;
";
    let expected = r"<added string 1>:1:19: error[call-no-architectural-cycle]: no architectural cycle counter is available on a WebAssembly target
    main :: () { t := get_cpu_cycle_count(); }
                      ^^^^^^^^^^^^^^^^^^^^^
";

    assert_eq!(rendered(source, Some(TargetCpu::Wasm)), expected);
}

#[test]
fn a_code_parameter_without_dollar_says_to_add_it() {
    let source = r"m :: (c: ..Code) #expand { #insert c[0]; }
main :: () { m(#code {}); }
";
    let message = rendered(source, None);

    assert!(
        message.contains(
            "help: a `Code` only exists while compiling: declare the parameter `$c: ..Code`"
        ),
        "{message}"
    );
}

#[test]
fn a_variable_only_an_untyped_lambda_names_could_not_be_inferred() {
    let source = r"f :: (g: (x: $T) -> T, y: int) -> int { return y; }
main :: () { f(a => a, 2); }
";
    let message = rendered(source, None);

    assert!(
        message.contains("could not infer polymorphic type `$T`"),
        "{message}"
    );
}
