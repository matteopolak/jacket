// An index that is only known at run time fails the bounds check when the program runs.
#import "Basic";

main :: () {
    values: [4] int;
    index := 4;

    values[index] = 1;
    print("%\n", values[0]);
}

// test.mode: "fault"
// test.exit_code: 1
// test.error_contains: "array bounds check failed: index 4 is outside an array of 4 elements"
