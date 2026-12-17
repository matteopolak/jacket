//! A `#char` literal is a `u8` where nothing constrains it, and widens to any integer type that
//! is expected.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::sema::ProgramSource;
use test_support::compiler::bare_compiler as compiler;

const SOURCE: &str = r#"
byte :: (b: u8) -> s64 { return b; }
wide :: (w: s64) -> s64 { return w; }
generic :: (x: $T) -> s64 { #if T == u8 return 1; else return 2; }

check :: () -> s64 {
    plain := #char "1";
    small: u8 = #char "A";
    mid: u32 = #char "A";

    a := generic(#char "a");
    b := generic(97);
    c := byte(#char "a");
    d := wide(#char "a");
    e := wide(plain);

    return a * 10000 + b * 1000 + c + d + e + small + mid;
}

#assert(type_of(#char "1") == u8);
#assert(check() == 10000 + 2000 + 97 + 97 + 49 + 65 + 65);
"#;

#[test]
fn a_char_literal_is_a_byte_that_widens() {
    let mut c = compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(SOURCE.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }
}
