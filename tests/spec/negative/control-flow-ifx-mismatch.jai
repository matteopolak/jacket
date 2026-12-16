// Both branches of an ifx must agree in type.
#import "Basic";

main :: () {
    flag := true;
    value := ifx flag then 1 else "one";
    print("%\n", value);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "the branches of `ifx` have different types"
