// More results than the C convention returns in registers (three integers, three floats, both mixed), and float to narrow integer casts.
#import "Basic";

integers :: (a: int) -> int, int, u8 {
    return a, a * 2, cast(u8) (a + 1);
}

floats :: (x: float64) -> float64, float64, float32 {
    return x, x * 2, cast(float32) (x + 0.5);
}

mixed :: (a: int, x: float64) -> int, float64, int, float64, s16, float32 {
    return a, x, a + 1, x + 1, cast(s16) -a, cast(float32) x;
}

forward :: (a: int) -> int, int, u8 {
    p, q, r := integers(a);

    return r, q, cast(u8) p;
}

narrow :: (x: float64) -> u8, s8, u16, s16 {
    return cast(u8) x, cast(s8) -x, cast(u16) (x * 100), cast(s16) (-x * 100);
}

main :: () {
    a, b, c := integers(20);

    assert(a == 20 && b == 40 && c == 21);

    x, y, z := floats(1.5);

    assert(x == 1.5 && y == 3 && z == 2);

    i, f, j, g, k, h := mixed(7, 2.25);

    assert(i == 7 && f == 2.25 && j == 8 && g == 3.25 && k == -7 && h == 2.25);

    p, q, r := forward(5);

    assert(p == 6 && q == 10 && r == 5);

    u, s, w, t := narrow(100.75);

    assert(u == 100 && s == -100 && w == 10075 && t == -10075);

    print("ok\n");
}
// Ours: the C calling convention jaic's backends use for several results and float-to-integer casts
