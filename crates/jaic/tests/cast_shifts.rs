//! Explicit widening and SDK encoding of shifts.
use jaic::sema::ProgramSource;
use test_support::compiler::bare_compiler as compiler;

const SOURCE: &str = include_str!("../../../tests/compiler/semantics/cast-shift-widths.jai");


#[test]
fn explicit_widening_preserves_constant_and_runtime_shift_bits() {
    let mut c = compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(format!(
        "{SOURCE}\n#assert(check()==0);"
    ))]) {
        panic!("{}", error.render(&c.src.sources));
    }
}

#[test]
fn shift_use_does_not_remove_checked_cast_errors() {
    for (source, expected) in [
        ("#assert((cast(u8) 256) << 1 == 0);", "out of range"),
        ("#assert((cast(u32) -1) >> 1 == 0);", "out of range"),
        ("#assert((cast(s8) 128) << 1 == 0);", "out of range"),
        (
            "narrow :: (value:u32) -> u8 {return cast(u8) value;} #assert(narrow(256) << 1 == 0);",
            "overflows",
        ),
    ] {
        let mut c = compiler();
        let error = c
            .compile_sources(&[ProgramSource::String(source.into())])
            .expect_err("checked out-of-range cast must still reject or trap");
        let rendered = error.render(&c.src.sources);

        assert!(error.message.contains(expected), "{rendered}");
    }
}

#[test]
fn a_prefix_operator_before_a_cast_applies_to_the_casts_shift() {
    let mut c = compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(
        "shifted :: (n: u64) -> u64 { return ~cast(u64) 0 << n; }
        parenthesized :: (n: u64) -> u64 { return (~cast(u64) 0) << n; }
        #assert(shifted(3) == 0xffff_ffff_ffff_ffff);
        #assert(parenthesized(3) == 0xffff_ffff_ffff_fff8);
        #assert((~cast(u64) 0 << 3) == 0xffff_ffff_ffff_ffff);"
            .into(),
    )]) {
        panic!("{}", error.render(&c.src.sources));
    }
}

#[test]
fn a_cast_modifier_written_in_the_call_form_says_how_to_write_it() {
    for (modifier, target) in [("trunc", "u8"), ("no_check", "s16")] {
        let source = format!(
            "narrow :: (v: u64) -> {target} {{ return cast({target}, {modifier}) (v & 1); }} #run narrow(1);"
        );
        let mut c = compiler();
        let error = c
            .compile_sources(&[ProgramSource::String(source)])
            .expect_err("the modifier is not a value");
        let rendered = error.render(&c.src.sources);

        assert!(
            rendered.contains(&format!("cast,{modifier}({target}) value")),
            "{rendered}"
        );
        assert!(!rendered.contains("#import"), "{rendered}");
    }
}
