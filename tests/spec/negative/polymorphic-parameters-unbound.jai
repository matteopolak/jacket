// Every polymorphic variable of the header must get a type from the call.
#import "Basic";

f :: (a: $T, b: $U) -> int {
    return 1;
}

main :: () {
    f(1);
}
