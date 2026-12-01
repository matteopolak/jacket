//! Numeric literal contracts from the language and `Jai_Lexer` specifications.

use jaic::sema::ProgramSource;
use test_support::compiler::bare_compiler;

fn check(source: &str) {
    let mut c = bare_compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }
}

/// The rendered error `source` fails with.
fn failure(source: &str) -> String {
    let mut c = bare_compiler();

    match c.compile_sources(&[ProgramSource::String(source.into())]) {
        Ok(()) => panic!("compiled: {source}"),
        Err(error) => error.render(&c.src.sources),
    }
}

#[test]
fn compile_time_code_cannot_write_into_a_string_literal() {
    let error = failure(
        "change :: () -> u8 { s := \"abc\"; s[1] = #char \"x\"; return s[1]; } #assert(#run change() == #char \"x\");",
    );

    assert!(
        error.contains("cannot write to a string literal or other constant"),
        "{error}"
    );
    assert!(error.contains("copy_string"), "{error}");
}

#[test]
fn equal_string_literals_stay_unchanged_when_a_copy_is_written() {
    check(
        "change :: () -> u8 { s := \"abc\"; buf: [3]u8; for i: 0..2 buf[i] = s[i]; buf[1] = #char \"x\"; return buf[1] + \"abc\"[1]; } #assert(#run change() == #char \"x\" + #char \"b\");",
    );
}

#[test]
fn decimal_literals_default_to_float64_whatever_their_digits() {
    check(
        "#assert(type_of(16777216.0) == float64); #assert(type_of(12345678.5) == float64); #assert(type_of(0.1234567) == float64); #assert(type_of(0.12345678) == float64); #assert(type_of(0.123456789) == float64); #assert(type_of(0.300000000000) == float64); #assert(type_of(1.1234_5678) == float64);",
    );
}

#[test]
fn contextual_string_record_literal_is_valid_as_a_call_argument() {
    check(
        "measure :: (s: string) -> int #no_context { return s.count; } text :: \"orchid\"; #assert(measure(.{text.count, text.data}) == 6); #assert(measure(.{count=3, data=text.data}) == 3);",
    );
}

#[test]
fn typed_array_literals_keep_the_written_element_type() {
    check(
        "bytes :: u8.[1, 2, 3]; rows :: [2]u64.[.[3, 4], .[5, 6], .[7, 8]]; #assert(type_of(bytes) == [3]u8); #assert(type_of(rows) == [3][2]u64); #assert(rows[1][0] == 5);",
    );
}

#[test]
fn type_only_indexing_describes_an_array_field_element_without_reading_storage() {
    check(
        "Packet :: struct { values: [4]u16; rows: [2][3]s32; } #assert(type_of(Packet.values[0]) == u16); #assert(type_of(Packet.rows[0][1]) == s32);",
    );
}

#[test]
fn scalar_float_intrinsics_decode_their_actual_register_width() {
    check(
        r"
        sqrt :: (x: float32) -> float32 #intrinsic;
        sqrt :: (x: float64) -> float64 #intrinsic;
        sin :: (x: float32) -> float32 #intrinsic;
        cos :: (x: float32) -> float32 #intrinsic;
        floor :: (x: float32) -> float32 #intrinsic;
        ceil :: (x: float32) -> float32 #intrinsic;
        round :: (x: float32) -> float32 #intrinsic;
        trunc :: (x: float32) -> float32 #intrinsic;
        fabs :: (x: float32) -> float32 #intrinsic;
        #assert(sqrt(cast(float32) 9) == 3);
        #assert(sqrt(cast(float64) 16) == 4);
        #assert(sin(cast(float32) 0) == 0 && cos(cast(float32) 0) == 1);
        #assert(floor(cast(float32) 1.75) == 1 && ceil(cast(float32) -1.75) == -1);
        #assert(round(cast(float32) -1.5) == -2 && trunc(cast(float32) -1.75) == -1);
        #assert(fabs(cast(float32) -3) == 3);
        #assert(cast,force(u32) sqrt(0h80000000) == 0x80000000);
    ",
    );
}

#[test]
fn scalar_float_intrinsics_reject_inconsistent_signatures() {
    for source in [
        "sqrt :: (x: s32) -> s32 #intrinsic; #run sqrt(9);",
        "sqrt :: (x: float32) -> float64 #intrinsic; #run sqrt(cast(float32) 9);",
        "sqrt :: (x: float32, y: float32) -> float32 #intrinsic; #run sqrt(cast(float32) 9, cast(float32) 1);",
    ] {
        let mut c = bare_compiler();
        let error = c
            .compile_sources(&[ProgramSource::String(source.into())])
            .expect_err("invalid floating intrinsic signature accepted");

        assert!(
            error.message.contains("floating intrinsic signature"),
            "{}",
            error.render(&c.src.sources)
        );
    }
}

#[test]
fn hex_float_spellings_require_four_eight_or_sixteen_digits() {
    for literal in ["0h0", "0h123", "0h12345", "0h123456789", "0h123456789abcde"] {
        let mut c = bare_compiler();
        let result = c.compile_sources(&[ProgramSource::String(format!("value :: {literal};"))]);

        assert!(
            result.is_err(),
            "invalid bit pattern width accepted: {literal}"
        );
    }

    check(
        "#assert(type_of(0h3c00) == float32); #assert(type_of(0h3f800000) == float32); #assert(type_of(0h3ff0000000000000) == float64);",
    );
}

#[test]
fn only_an_out_of_range_literal_refuses_float32_through_aliases_and_constant_arithmetic() {
    for source in [
        "value: float32 = 1.0e39;",
        "big :: 1.0e39; alias :: big; value: float32 = alias;",
        "big :: 1.0e39; value: float32 = -big;",
        "big :: 1.0e39; value: float32 = big + 0.0;",
        "consume :: (x: float32) {} main :: () { consume(1.0e39); }",
    ] {
        let mut c = bare_compiler();

        assert!(
            c.compile_sources(&[ProgramSource::String(source.into())])
                .is_err(),
            "required precision was silently narrowed: {source}"
        );
    }

    check(
        "value: float32 = 0.123456789; precise :: 0.123456789; alias :: precise; kept: float32 = alias; narrowed: float32 = cast(float32) 1.0e39; #assert(type_of(narrowed) == float32); consume :: (x: float32) {} main :: () { consume(0.123456789); }",
    );
    check(
        "select :: (x: float32) -> int { return 32; } select :: (x: float64) -> int { return 64; } #assert(select(0.123456789) == 64); #assert(select(2) == 64); #assert(type_of(0.0 + 0.12345678) == float64);",
    );
}

#[test]
fn a_call_expected_to_give_a_float_type_gives_it_to_its_untyped_number_arguments() {
    check(
        r"
        twice :: (x: float32) -> float32 { return x * 2; }
        twice :: (x: float64) -> float64 { return x * 2; }
        larger :: (a: $T, b: T) -> T { return ifx a > b then a else b; }
        log2 :: (x: $T) -> T { return twice(x) / twice(2); }
        main :: () {
            from_integer: float32 = twice(2);
            from_float: float32 = twice(0.5);
            inferred: float32 = larger(0.5, 1.5);
            x: float32 = 8;
            #assert(type_of(x / twice(2)) == float32);
            #assert(type_of(log2(x)) == float32);
            #assert(type_of(log2(cast(float64) 8)) == float64);
            #assert(type_of(twice(2)) == float64);
            #assert(type_of(larger(0.5, 1.5)) == float64);
            wide: float64 = twice(2);
        }
        ",
    );
}

fn literal_record_flags(literal: &str) -> i64 {
    use jaic::records::{FieldRef, Item, RecordTag, Records};
    let mut c = bare_compiler();

    c.compile_sources(&[ProgramSource::String(format!("value :: {literal};"))])
        .unwrap();
    let mut records = Records::default();
    let message = c.export_typechecked(&mut records).unwrap();
    let Some(FieldRef::List(list)) = records.field(message, "declarations") else {
        panic!("declarations missing");
    };
    let Some(Item::Ref(typed)) = list.get(0) else {
        panic!("typechecked declaration missing");
    };
    let Some(FieldRef::Ref(decl)) = records.field(typed, "expression") else {
        panic!("declaration missing");
    };
    let Some(FieldRef::Ref(value)) = records.field(decl, "expression") else {
        panic!("literal missing");
    };

    assert_eq!(records.get(value).unwrap().tag, RecordTag::CodeLiteral);

    match records.field(value, "value_flags") {
        Some(FieldRef::Int(v)) => v,
        None => 0,
        _ => panic!("flags have wrong type"),
    }
}

#[test]
fn literal_records_preserve_precision_radix_and_sign_flags() {
    assert_eq!(literal_record_flags("0.12345678"), 0x1 | 0x4 | 0x100);
    assert_eq!(literal_record_flags("0.5"), 0x1 | 0x4 | 0x100);
    assert_eq!(literal_record_flags("1.0e39"), 0x1 | 0x4 | 0x200);
    assert_eq!(
        literal_record_flags("-0.12345678"),
        0x1 | 0x4 | 0x40 | 0x100
    );
    assert_eq!(literal_record_flags("0xff"), 0x1 | 0x2);
    assert_eq!(literal_record_flags("0b101"), 0x1 | 0x20);
    assert_eq!(literal_record_flags("-7"), 0x1 | 0x40);
}
