// `#code,typed` typechecks its expression where it is written, even when nothing inserts it.
take :: (code: Code) #expand {}

main :: () {
    take(#code,typed 1 + "a");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `string`, found `s64`"
