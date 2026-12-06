// A polymorphic procedure that needs arguments cannot be called with none.
#import "Basic";

f :: (a: $T) -> int {
    return 1;
}

main :: () {
    f();
}
