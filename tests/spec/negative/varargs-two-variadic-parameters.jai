// A procedure has one variadic parameter at most.

f :: (a: ..int, b: ..string) {}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "a procedure has one variadic parameter at most"
