// `#modify` without a block names a procedure.

N :: 3;

f :: (x: $T) #modify N {}

main :: () {
    f(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`#modify` without a block needs the name of one procedure"
