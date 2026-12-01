#import "Basic";

describe :: (x: $T) {
    print("value %\n", x);
}

describe :: (x: *$T) {
    print("pointer to %\n", <<x);
}

main :: () {
    n := 3;
    describe(n);
}
