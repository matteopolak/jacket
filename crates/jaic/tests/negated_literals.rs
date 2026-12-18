//! Negating the literal one past a signed maximum gives that width's minimum.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::sema::ProgramSource;
use test_support::compiler::bare_compiler;

fn check(source: &str) {
    let mut c = bare_compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }
}

#[test]
fn negated_literals_give_every_signed_minimum() {
    check(
        "
        a: s8 = -128;
        b: s16 = -32768;
        c: s32 = -2147483648;
        d: s64 = -9223372036854775808;
        e: s128 = -170141183460469231731687303715884105728;
        MIN :: -170141183460469231731687303715884105728;
        typed : s128 : -170141183460469231731687303715884105728;
        #assert(e == MIN);
        #assert(typed == MIN);
        #assert(MIN + 1 == -170141183460469231731687303715884105727);
        #assert(cast,force(u128) e == 0x8000_0000_0000_0000_0000_0000_0000_0000);
        #assert(d == -9223372036854775807 - 1);
        #assert(a == -127 - 1);
        ",
    );
}
