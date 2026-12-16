// A value expected from a metaprogram that never supplies it is an error.
#import "Basic";

#placeholder WIDTH;

DOUBLE :: #run WIDTH * 2;

main :: () {
    print("%\n", DOUBLE);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`WIDTH` is a #placeholder that was never defined"
