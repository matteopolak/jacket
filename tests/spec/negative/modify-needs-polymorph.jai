// A block constrains polymorph variables, so a procedure without any cannot carry one.
#import "Basic";

plain :: (a: int) -> int #modify {
    return true;
} {
    return a;
}

main :: () {
    plain(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`#modify` needs polymorph variables"
