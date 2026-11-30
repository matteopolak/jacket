//! A hover breaks a signature wider than 80 columns across lines, one parameter per line.
use test_support::lsp::{at, open, uri};

const PROGRAM: &str = "show :: (format_string: string, args: ..Any, to_standard_error := false) -> bytes_printed: s64 {
    return 0;
}

main :: () {
    show(\"x\");
}
";

#[test]
fn a_long_procedure_signature_breaks_across_lines() {
    let s = open(PROGRAM);
    let text = s
        .hover(&uri(), at(PROGRAM, "show("))
        .unwrap()
        .expect("hover")
        .contents
        .value;

    assert!(
        text.contains(
            "show :: (\n    format_string: string,\n    args: ..Any,\n    to_standard_error := false,\n) -> bytes_printed: s64"
        ),
        "{text}"
    );
}
