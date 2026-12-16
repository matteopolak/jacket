// A polymorphic procedure cannot be a runtime value until its types are settled.
#import "Basic";

f :: (a: $T) -> T {
    return a;
}

main :: () {
    g := f;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "needs arguments to determine its types"
