// A bake can only fix a parameter the procedure has.
#import "Basic";

scale :: (a: int, b: int) -> int {
    return a * b;
}

main :: () {
    doubled := #bake_arguments scale(c = 2);

    print("%\n", doubled(3));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "no parameter named `c` to bake"
