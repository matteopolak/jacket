// A constant's value cannot be altered after its declaration.
#import "Basic";

LIMIT :: 4;

main :: () {
    LIMIT += 1;
    print("%\n", LIMIT);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot assign to constant `LIMIT`"
