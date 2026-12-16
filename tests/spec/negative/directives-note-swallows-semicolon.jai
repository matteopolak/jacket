// A note's text runs to whitespace, so `@tag;` is the note `tag;` and the statement has no end.
Holder :: struct {
    first: int = 1 @tag;
    next: int;
}

main :: () {
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `next`"
