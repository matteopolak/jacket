// A lambda that writes a parameter's type binds the `$T` the parameter type names there.
#import "Basic";

one :: (g: (x: $T) -> T, y: int) -> int {
    return cast(int) g(cast(T) y);
}

two :: (g: (x: $T, y: T) -> T, a: int, b: int) -> int {
    return cast(int) g(cast(T) a, cast(T) b);
}

result :: (g: (x: $T) -> $R, x: T) -> R {
    return g(x);
}

main :: () {
    print("% %\n", one((a: int) => a * 2, 4), one((a: u8) => a + 1, 255));
    print("% %\n", two((a: int, b) => a + b, 1, 2), two((a, b: s32) => a * b, 3, 4));
    r := result((v: float32) => v / 2, 3);
    print("% %\n", type_of(r), r);
}

// test.stdout: "8 0\n3 12\nfloat32 1.5\n"
// Ours: polymorph inference from the types a lambda writes
