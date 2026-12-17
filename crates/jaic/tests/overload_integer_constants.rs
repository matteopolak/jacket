//! An integer constant expression is an integer between overloads, even when another candidate
//! takes a float.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::sema::ProgramSource;
use test_support::compiler::bare_compiler as compiler;

const SOURCE: &str = r"
pick :: (x: $T/.[s8, u8, s16, u16, s32, u32, s64, u64], $scale: s64) -> s64 { return 1; }
pick :: (x: float32) -> s64 { return 2; }

check :: () -> s64 {
    SCALE :: 256;
    count: s32 = 3;

    a := pick(SCALE * 2, SCALE);
    b := pick(SCALE + 1, 256);
    c := pick(-SCALE, SCALE);
    d := pick(1.5);
    e := pick(count * 2.0);

    return a * 10000 + b * 1000 + c * 100 + d * 10 + e;
}

#assert(check() == 11122);
";

#[test]
fn constant_integer_arithmetic_reaches_an_integer_overload() {
    let mut c = compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(SOURCE.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }
}
