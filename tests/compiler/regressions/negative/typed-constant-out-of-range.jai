// A constant with a declared type has to fit it, as a variable's value does.
LIMIT: u8 : 1000;

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "constant 1000 does not fit in u8"
// Ours: what jaic gives a typed constant out of its type's range
