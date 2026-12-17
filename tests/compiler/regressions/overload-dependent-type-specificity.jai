// A parameter typed by a member of a bound polymorphic type (`V.T`) is as specific as a
// concrete type (`float`), so the vector overload beats the generic one even for a literal.
#import "Basic";

Vec :: struct(T: Type) {
    x, y: T;
}

lerp :: (a: $R, b: R, t: float) -> R {
    return a;
}

lerp :: (a: $V/Vec, b: V, t: V.T) -> V {
    return b;
}

main :: () {
    a := Vec(float32).{ 1, 2 };
    b := Vec(float32).{ 3, 4 };

    r := lerp(a, b, 0.5);

    print("%\n", r.x);
    assert(r.x == 3);
}
// Cites: [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:18], [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 1:44:45]
