// A leading-dot value cannot index an array: the subscript type is an integer, not the enum.
Cursor :: enum {
    ARROW;
    IBEAM;
}

main :: () {
    table: [2] int;
    x := table[.IBEAM];
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot infer `.IBEAM` for type s64"
