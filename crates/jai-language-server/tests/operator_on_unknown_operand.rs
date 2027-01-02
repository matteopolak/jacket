//! A variable whose initializer failed has no known type. Using it with an operator reports the
//! initializer's error and nothing about the overloads of the operator.
use test_support::lsp::server::Setup;

const SOURCE: &str = "Holder :: struct { count: s64; }
operator == :: (a: Holder, b: Holder) -> bool { return a.count == b.count; }
operator == :: (a: Holder, b: s64) -> bool { return a.count == b; }
main :: () {
    broken := missing_call();
    other: Holder;
    if broken == other { }
    if other == broken { }
    byte: u8;
    if broken[0] == byte { }
    if byte == broken[1] { }
}
";

#[test]
fn an_operand_of_unknown_type_adds_no_operator_error() {
    let (mut server, main) = Setup::stdlib().open(SOURCE);
    let errors: Vec<String> = server
        .diagnostics(&main)
        .into_iter()
        // Not the hints published at the places a note points to.
        .filter(|d| d.code == "check" && d.severity != 4)
        .map(|d| d.message.lines().next().unwrap_or_default().to_string())
        .collect();

    assert_eq!(errors, ["unknown identifier `missing_call`"], "{SOURCE}");
}
