// A backticked name outside a macro is an error.
#import "Basic";

main :: () {
    total := 1;

    `total += 1;
    print("%\n", total);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "backtick names are only valid inside macros"
