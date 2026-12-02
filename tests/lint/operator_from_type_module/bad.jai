#import "Basic";
Math :: #import "Math";

sum_of :: (a: $T, b: T) -> T {
    return a + b;
}

main :: () {
    u := Math.Vector2.{ 1, 2 };
    v := Math.Vector2.{ 3, 4 };

    w := u + v;
    n := -u;

    u += v;
    same := u == v;
    g := sum_of(u, v);

    print("% % % % %\n", w, n, u, same, g);
}
