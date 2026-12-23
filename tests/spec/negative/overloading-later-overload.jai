// In a procedure body, a call may not come before a later overload of its name.
take :: (x: float) {}

main :: () {
    take(1);
    take :: (x: int) {}
}

// test.mode: "check-fail"
// test.diagnostic_contains: "called before an overload of it that this body declares later"
