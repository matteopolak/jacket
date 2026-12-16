// An index that is statically known to be out of range is reported at compile time.
#import "Basic";

main :: () {
    values: [4] int;

    values[4] = 1;
    print("%\n", values[0]);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "Subscript is out of array bounds"
