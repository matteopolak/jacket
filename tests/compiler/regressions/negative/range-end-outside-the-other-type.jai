// The end without a type takes the other end's type, so it has to fit it.
main :: () {
    narrow: u8 = 3;

    for narrow..300 {}
}

// test.mode: "check-fail"
// test.diagnostic_contains: "constant 300 does not fit in u8"
// Ours: what jaic gives an end of a range that has no type
