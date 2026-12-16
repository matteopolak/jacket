// A large value iterated by value cannot be assigned through `it`; iterate by pointer instead.
#import "Basic";

Big :: struct {
    cells: [100] int;
}

main :: () {
    bigs: [2] Big;

    for bigs {
        it.cells[0] = 1;
    }

    print("%\n", bigs[0].cells[0]);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "Can't assign to a large-value iterator"
