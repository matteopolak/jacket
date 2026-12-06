// `$T` fixes the type that the other parameters check.
#import "Basic";

add :: (p: $T, q: T) -> T {
    return p + q;
}

main :: () {
    add(1, "s");
}
