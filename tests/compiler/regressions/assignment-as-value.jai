// An assignment may be the value of another: the inner one runs first and its value is the
// target's new value. The target is evaluated once.
#import "Basic";

V :: struct {
    x, y: s64;
}

calls := 0;

next :: () -> s64 {
    calls += 1;
    return calls - 1;
}

main :: () {
    a, b, c: s64;

    a = b = c = 7;
    assert(a == 7 && b == 7 && c == 7, "% % %", a, b, c);

    p := 4;
    end := 0;
    end = p += 1;
    assert(end == 5 && p == 5, "% %", end, p);

    n := 100;
    r := 0;

    r = n -= 1;
    assert(r == 99 && n == 99, "% %", r, n);

    r = n *= 2;
    assert(r == 198 && n == 198, "% %", r, n);

    r = n /= 3;
    assert(r == 66 && n == 66, "% %", r, n);

    r = n %= 10;
    assert(r == 6 && n == 6, "% %", r, n);

    r = n |= 9;
    assert(r == 15 && n == 15, "% %", r, n);

    r = n &= 12;
    assert(r == 12 && n == 12, "% %", r, n);

    r = n ^= 5;
    assert(r == 9 && n == 9, "% %", r, n);

    r = n <<= 2;
    assert(r == 36 && n == 36, "% %", r, n);

    r = n >>= 3;
    assert(r == 4 && n == 4, "% %", r, n);

    v := V.{ 1, 2 };
    h := 0;

    v.y = h = v.y + 5;
    assert(v.y == 7 && h == 7, "% %", v.y, h);

    // The inner target `data[next()]` is evaluated once.
    data: [4] s64;
    out := 0;

    out = data[next()] += 3;
    assert(calls == 1 && out == 3 && data[0] == 3, "% % %", calls, out, data[0]);

    data[next()] = out = 9;
    assert(calls == 2 && out == 9 && data[1] == 9, "% % %", calls, out, data[1]);

    q: *s64 = *a;

    r = q.* = 11;
    assert(r == 11 && a == 11, "% %", r, a);

    // Parenthesized, an assignment is a value inside a larger expression.
    t := 0;
    s := 5 + (t = 3) * 2;

    assert(s == 11 && t == 3, "% %", s, t);

    u: float = 1;
    w: float = 0;
    w = u += 0.5;
    assert(w == 1.5 && u == 1.5, "% %", w, u);

    inner := V.{ 3, 4 };
    outer: V;

    outer = inner = V.{ 5, 6 };
    assert(outer.x == 5 && inner.y == 6, "% %", outer, inner);

    print("ok\n");
}
