#import "Basic";

show :: (x: $T) {
    print("value %\n", x);
}

show :: (x: string) {
    print("string %\n", x);
}

show_pointer :: (x: *$T) {
    print("pointer %\n", <<x);
}

pair :: (a: $T, b: $T) {
    print("% %\n", a, b);
}

pair :: (a: *$T, b: int) {
    print("% %\n", <<a, b);
}

main :: () {
    n := 3;
    show(n);
    show_pointer(*n);
    pair(1, 2);
}
