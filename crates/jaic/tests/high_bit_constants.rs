//! A constant computed from a high-bit `s64` keeps the number written through a module's
//! parameters, given or defaulted.
//!
//! Ours: a constant keeps the value it would have written in place.

use test_support::compiler::compile_with_modules as compile;

const BITS: &str = "#module_parameters (GIVEN: u64 = 0, DEFAULTED: u64 = 0xFFFF_FFFF_FFFF_FFFF / 10, \
                    NARROW: u32 = 0);\nWANTED :: 0x1999_9999_9999_9999;\n";

#[test]
fn a_module_argument_and_a_default_are_the_values_written_in_place() {
    let main = "#import \"Bits\"(GIVEN = TENTH, NARROW = MAX >> 32);\n\
                TENTH :: MAX / 10;\nMAX :: 0xFFFF_FFFF_FFFF_FFFF;\n\
                #assert GIVEN == WANTED;\n#assert DEFAULTED == WANTED;\n\
                #assert NARROW == 0xFFFF_FFFF;\nmain :: () {}";
    let outcome = compile(main, &[("Bits", BITS)]).map_err(|error| error.message);

    assert_eq!(outcome, Ok(()));
}
