// A `#modify` without a block names a procedure.
small :: 5;

f :: (x: $T) #modify small {
}

main :: () {
    f(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`#modify` without a block needs the name of one procedure"
