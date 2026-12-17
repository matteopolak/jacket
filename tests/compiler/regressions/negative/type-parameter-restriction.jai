// `$T: Type/Node` rejects a type that is not `Node` and has no `Node` base, even one with the
// same members.
Node :: struct {
    id: int;
}

Plain :: struct {
    id: int;
}

make :: ($T: Type / Node) -> T {
    t: T;
    return t;
}

main :: () {
    p := make(Plain);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "Plain does not satisfy the restriction `Node`"
// test.positive_baseline: "type-parameter-restriction"
// Cites: [@jblow-stream-2020-12-03-programming-3, 2:54:04], [@jblow-stream-2026-02-07-slow-day-lets-get-it-done, 0:11:41]
