// The empty code has no type.

N :: #code,null;

main :: () {
    T :: N.type;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`#code,null` holds no expression, so it has no type"
