// An `#insert` at file scope can add declarations but not statements.
counter := 1;

#insert "counter = 5;";

main :: () {
}

// test.mode: "check-fail"
// test.diagnostic_contains: "this statement is not allowed at file scope"
