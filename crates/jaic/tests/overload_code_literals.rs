//! A `#code` literal picks the `Code` overload, wherever it is declared among the candidates.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::sema::ProgramSource;
use test_support::compiler::bare_compiler as compiler;

const SOURCE: &str = r"
Result :: enum { OK; FAIL; }

f :: (a: s32, callback: (Result, bool) -> ()) -> s64 { return 1; }
f :: (a: s32, code: Code) -> s64 #expand { `z := 5; #insert code; return z; }

check :: () -> s64 {
    return f(1, #code { z += 2; });
}

#assert(check() == 7);
";

#[test]
fn code_literal_skips_procedure_typed_overload_declared_first() {
    let mut c = compiler();

    if let Err(error) = c.compile_sources(&[ProgramSource::String(SOURCE.into())]) {
        panic!("{}", error.render(&c.src.sources));
    }
}
