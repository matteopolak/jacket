// Setting a cast modifier twice is an error.
#import "Basic";

main :: () {
    value := 300;
    print("%\n", cast,no_check,no_check(u8) value);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "this cast modifier is already set"
