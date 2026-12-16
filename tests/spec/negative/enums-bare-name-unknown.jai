// A bare name that is a member of no enum stays an unknown identifier.
Cursor :: enum {
    ARROW;
    IBEAM;
}

main :: () {
    c: Cursor = NOWHERE;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `NOWHERE`"
