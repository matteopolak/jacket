// A Scope is not stored in a struct.
Holder :: struct {
    where: Scope;
}

main :: () {
    holder: Holder;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a `Scope` exists only at compile time"
