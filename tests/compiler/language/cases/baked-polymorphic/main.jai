// Ours: that jaic makes a polymorphic procedure for the type a `$` parameter asks for.
#import "Basic";

add :: (a: $T, b: T) -> T {
    return a + b;
}

less :: (a: $T, b: T) -> bool {
    return a < b;
}

apply :: ($f: (int, int) -> int, x: int) -> int {
    return f(x, x);
}

ordered :: (a: $T, b: T, $cmp: (T, T) -> bool) -> bool {
    return cmp(a, b);
}

S :: struct($f: (int, int) -> int) {
    x: int;
}

doubled :: #bake_arguments apply(f = add);

main :: () {
    print("% % %\n", apply(add, 3), ordered(1, 2, less), doubled(4));
    print("%\n", S(add).f(1, 2));
}
