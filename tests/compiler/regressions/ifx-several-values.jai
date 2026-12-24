// Ours: an `ifx` whose branches give several values gives each name its own value and type.
#import "Basic";

taken: int;

first :: () -> int, string {
    taken += 1;
    return 1, "one";
}

second :: () -> int, string {
    taken += 10;
    return 2, "two";
}

narrow :: () -> u8, float32 {
    return 3, 0.5;
}

wide :: () -> s64, float64 {
    return 400, 2.5;
}

three :: () -> int, int, int {
    return 7, 8, 9;
}

pair :: (x: int) -> int, int #expand {
    return x, x + 1;
}

forward :: (c: bool) -> int, string {
    return ifx c then first() else second();
}

check :: (c: bool) {
    a, b := ifx c then first() else second();

    print("% % % %\n", a, b, type_of(a), type_of(b));

    a, b = ifx c then second() else first();
    print("% %\n", a, b);

    d, e := (ifx c then first() else second());

    print("% %\n", d, e);

    f, g := ifx c then (ifx c then second() else first()) else first();

    print("% %\n", f, g);

    h, i := ifx c first() else second();

    print("% %\n", h, i);

    // Without `else`, every name gets its default value.
    j, k := ifx c then second();

    print("% '%'\n", j, k);

    l, m: int;
    l, m = ifx c then pair(20) else pair(30);
    print("% %\n", l, m);

    n, o := ifx c then narrow() else wide();

    print("% % % %\n", n, o, type_of(n), type_of(o));

    p, q: s64 = ifx c then pair(40) else pair(50);
    r, s, t := ifx c then three();

    print("% % % % %\n", p, q, r, s, t);

    u, v := forward(c);

    print("% %\n", u, v);

    // One name takes the first value, whatever the other branch gives.
    w := ifx c then first() else 50;
    x := ifx c then three() else second();

    print("% %\n", w, x);

    // Branches of one value still give it to every name.
    y, z := ifx c then 60 else 70;

    print("% %\n", y, z);
}

main :: () {
    check(true);
    check(false);

    // A constant condition keeps every value too.
    a, b := ifx true then first() else second();
    c, d := #ifx false then first() else second();

    print("% % % %\n", a, b, c, d);

    taken = 0;
    e, f := ifx a > 0 then first() else second();

    print("% % %\n", e, f, taken);
}
