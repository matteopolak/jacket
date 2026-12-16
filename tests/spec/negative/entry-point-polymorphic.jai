#import "Basic";

main :: (x: $T) {
    print("%\n", x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "polymorphic procedure `main` needs arguments to determine its types"
