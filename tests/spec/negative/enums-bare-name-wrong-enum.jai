// A bare name is looked up in the enum the context expects, not in every enum.
Cursor :: enum {
    ARROW;
    IBEAM;
}

Other :: enum {
    SPOT;
}

main :: () {
    other: Other;
    c: Cursor = SPOT;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `SPOT`"
