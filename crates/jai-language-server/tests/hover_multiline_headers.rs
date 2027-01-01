//! A hover shows a whole declaration header, even one written over several lines, as one line.
use test_support::lsp::server::{Expect, Expect::*, Setup};

const PROGRAM: &str = "copy :: (
    using source: Bits, // the bits to copy
    extra: s64 = 0,
) -> Bits {
    return source;
}

Pair :: struct (
    A: Type,
    B: Type
) {
    a: A;
    b: B;
}

Bits :: struct { count: s64; }

main :: () {
    b: Bits;
    c := copy(b);
    p: Pair(s64, bool);
}
";

#[track_caller]
fn check(cursor: &str, expected: &[Expect]) {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);

    server.hover(&main, cursor).check(expected);
}

#[test]
fn a_multi_line_procedure_header_shows_every_parameter() {
    for cursor in ["copy ::", "copy(b)"] {
        check(
            cursor,
            &[
                Has("copy :: (using source: Bits, extra: s64 = 0) -> Bits"),
                Lacks("bits to copy"),
                Lacks("return"),
            ],
        );
    }
}

#[test]
fn a_multi_line_polymorphic_struct_shows_every_parameter() {
    check("Pair ::", &[Has("Pair :: struct (A: Type, B: Type)")]);
}
