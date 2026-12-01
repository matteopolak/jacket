#import "Basic";

show :: (x: $T) {
    print("value %\n", x);
}

show :: (x: *$T) {
    print("pointer %\n", <<x);
}

store :: (a: int, x: $T) {
    print("% %\n", a, x);
}

store :: (a: int, x: *$U) {
    print("% %\n", a, <<x);
}

main :: () {
    n := 3;
    show(n);
    store(1, n);
}
