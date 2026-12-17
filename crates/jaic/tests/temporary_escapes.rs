//! The check that a stack copy lowering made never leaves its procedure (`ir::escapes`) stays
//! quiet on addresses the program itself returns or keeps, right or wrong.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

fn compile(source: &str) -> Result<(), String> {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));

    c.compile_sources(&[ProgramSource::String(source.into())])
        .map_err(|e| e.render(&c.src.sources))
}

#[test]
fn addresses_the_program_takes_itself_are_not_compiler_temporaries() {
    compile(
        r#"
#import "Basic";
Pair :: struct { a: s64; b: s64; }
TABLE :: s64.[1, 2, 3];
PAIR :: Pair.{ 1, 2 };
KEPT: *s64;
make :: () -> s64 { return 7; }
pair :: () -> Pair { return .{ 3, 4 }; }
local :: () -> *s64 { x := 1; return *x; }
call_result :: () -> *s64 { return *make(); }
call_member :: () -> *s64 { return *pair().b; }
parameter :: (p: Pair) -> *s64 { return *p.b; }
element :: (i: s64) -> *s64 { return *TABLE[i]; }
member :: () -> *s64 { return *PAIR.b; }
iterated :: () -> *s64 { for * TABLE if it.* == 2 return it; return null; }
boxed :: () -> Any { return TABLE[1]; }
kept :: () { x := make(); KEPT = *x; }
in_result :: () -> [] s64 { return TABLE; }
main :: () {
    assert(element(1) == element(1));
    assert(member().* == 2);
    assert(iterated().* == 2);
    print("% % % % % % %\n", local() != null, call_result() != null, call_member() != null, parameter(.{ 1, 2 }) != null, boxed(), in_result(), make());
    kept();
}
"#,
    )
    .unwrap();
}
