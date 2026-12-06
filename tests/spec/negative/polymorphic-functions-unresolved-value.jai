// A polymorphic procedure cannot be a runtime value until its types are settled.
#import "Basic";

f :: (a: $T) -> T {
    return a;
}

main :: () {
    g := f;
}
