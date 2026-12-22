// `..` spreads only into a variadic parameter.

count :: (values: [] int) {}

main :: () {
    values: [] int;
    count(..values);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "spreads into a variadic parameter"
