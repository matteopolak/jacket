// `$T/Base` rejects a type that is not the struct or one with it as an `#as` base.
#import "Basic";

Base :: struct {
    id: int;
}

f :: (a: $T/Base) -> int {
    return 1;
}

main :: () {
    f(3);
}
