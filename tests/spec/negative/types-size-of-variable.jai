// `size_of` takes a type.

main :: () {
    x := 5;
    y := size_of(x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`size_of` takes a type, and this is a value"
