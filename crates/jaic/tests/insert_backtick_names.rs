//! An `#insert` of a backtick name takes the code named in the caller of the macro.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::sema::ProgramSource;
use test_support::compiler::bare_compiler as compiler;

const SOURCE: &str = r"
register :: (value: s64) -> s64 { return value * 2; }

init :: () -> s64 #expand {
    result := 0;
    #insert `Block;
    return result;
}

Block :: #string ___JAI
    result = register(`seed);
___JAI;

seed :: 21;

#assert(init() == 42);
";

#[test]
fn a_backtick_name_after_insert_names_a_constant_of_the_caller() {
    let mut c = compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(SOURCE.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }
}
