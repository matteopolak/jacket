//! A procedure's hover names its `#modify` block without the block's code, however the block
//! is laid out.
use test_support::lsp::server::{Expect::*, Setup};

const PROGRAM: &str = "one_line :: ($n: s64) -> s64 #modify { return n > 0; } { return n; }

split :: ($n: s64) -> s64 #modify {
    return n > 0;
} {
    return n;
}

main :: () { x := one_line(1) + split(2); }
";

#[test]
fn a_modify_block_is_named_not_quoted() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    for name in ["one_line ::", "split ::"] {
        server
            .hover(&main, name)
            .check(&[Has("-> s64 #modify"), Lacks("return")]);
    }
}
