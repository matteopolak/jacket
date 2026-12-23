// Every compound assignment updates its target in place, and evaluates the target once.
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
    n := 100;

    n += 1;
    assert(n == 101, "%", n);
    n -= 2;
    assert(n == 99, "%", n);
    n *= 2;
    assert(n == 198, "%", n);
    n /= 3;
    assert(n == 66, "%", n);
    n %= 10;
    assert(n == 6, "%", n);
    n |= 9;
    assert(n == 15, "%", n);
    n &= 12;
    assert(n == 12, "%", n);
    n ^= 5;
    assert(n == 9, "%", n);
    n <<= 2;
    assert(n == 36, "%", n);
    n >>= 3;
    assert(n == 4, "%", n);

    u: float = 1;
    u += 0.5;
    assert(u == 1.5, "%", u);

    // A target with a side effect, `data[next()]`, is evaluated once.
    data: [4] s64;

    data[next()] += 3;
    assert(calls == 1 && data[0] == 3, "% %", calls, data[0]);

    values: [2] V;

    values[next() - 1].y -= 7;
    assert(calls == 2 && values[0].y == -7, "% %", calls, values[0].y);

    q: *s64 = *n;

    q.* += 11;
    assert(n == 15, "%", n);

    print("ok\n");
}
