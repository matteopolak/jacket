#import "Basic";
Math :: #import "Math";

using Math;

Meters :: struct {
    value: float32;
}

operator + :: (a: Meters, b: Meters) -> Meters {
    return .{ a.value + b.value };
}

operator - :: (a: Meters) -> Meters {
    return .{ -a.value };
}

sum_of :: (a: $T, b: T) -> T {
    return a + b;
}

main :: () {
    u := Vector2.{ 1, 2 };
    v := Vector2.{ 3, 4 };

    w := u + v;
    n := -u;

    u += v;
    same := u == v;
    g := sum_of(u, v);
    named := Math.operator +(u, v);

    m := Meters.{1} + Meters.{2};
    k := -m;

    print("% % % % % % % %\n", w, n, u, same, g, named, m, k);
}
