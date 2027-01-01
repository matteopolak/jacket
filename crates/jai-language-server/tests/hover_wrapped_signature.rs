//! A hover breaks a signature wider than 80 columns across lines, one parameter per line.
use test_support::lsp::server::{Expect::*, Setup};

const PROGRAM: &str = "show :: (format_string: string, args: ..Any, to_standard_error := false) -> bytes_printed: s64 {
    return 0;
}

main :: () {
    show(\"x\");
}
";

#[test]
fn a_long_procedure_signature_breaks_across_lines() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    server.hover(&main, "show(").check(&[Has(
        "show :: (\n    format_string: string,\n    args: ..Any,\n    to_standard_error := false,\n) -> bytes_printed: s64",
    )]);
}
