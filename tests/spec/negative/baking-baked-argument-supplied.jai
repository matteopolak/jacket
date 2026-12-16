// A baked procedure no longer takes the argument that was fixed.
#import "Basic";

scale :: (a: int, b: int) -> int {
    return a * b;
}

main :: () {
    doubled := #bake_arguments scale(a = 2);

    print("%\n", doubled(2, 3));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "too many arguments: it takes at most 1"
