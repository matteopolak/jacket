//! `0h` float bit patterns keep the type their width gives and their exact bits.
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
fn variables_inferred_from_hex_float_bit_patterns_keep_the_width_type() {
    check(
        "
        a_n_z_64 := 0h8000_0000_0000_0001;
        #assert(type_of(a_n_z_64) == float64);
        b := 0h3FF0_0000_0000_0000;
        #assert(type_of(b) == float64);
        h := 0h3F80_0000;
        #assert(type_of(h) == float32);
        d := 1.0;
        #assert(type_of(d) == float32);
        Holder :: struct { m := 0h8000_0000_0000_0001; }
        #assert(type_of(Holder.m) == float64);
        f :: (p := 0h8000_0000_0000_0001) -> float64 { return p; }
        g :: (p := 0h3F80_0000) -> float32 { return p; }
        #assert(cast,force(u64) a_n_z_64 == 0x8000_0000_0000_0001);
        #assert(cast,force(u64) f() == 0x8000_0000_0000_0001);
        #assert(cast,force(u32) g() == 0x3F80_0000);
        c := ifx size_of(int) == 8 then 0h3FF0_0000_0000_0000 else 0h4000_0000_0000_0000;
        #assert(type_of(c) == float64);
        e := 0h3FF0_0000_0000_0000 * 2;
        #assert(type_of(e) == float64);
        X :: 0h3FF0_0000_0000_0000;
        #assert(type_of(X) == float64);
        ",
    );
}
