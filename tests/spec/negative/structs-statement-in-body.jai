// A statement that only runs has no place among a struct's members.

S :: struct {
    x: int;
    if true {
        y: int;
    }
}

main :: () {
    s: S;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a statement cannot stand in a struct body"
