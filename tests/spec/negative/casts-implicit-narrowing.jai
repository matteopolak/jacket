// A conversion is refused when the target type has too little room.
#import "Basic";

main :: () {
    big: s64 = 70000;
    small: s16 = big;
    print("%\n", small);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `s16`, found `s64`"
