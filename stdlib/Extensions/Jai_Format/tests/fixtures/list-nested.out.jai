// Each list follows its own comma.
main :: () {
    f(a, g(
        b,
        c,
    ), d);
    f(a, g(b, c), d);
    f(a, g(
        b,
        c,
    ), d);
    f(
        a,
        g(
            b,
            c,
        ),
        d,
    );
    h(
        i(j(
            1,
            2,
        ), 3),
        4,
    );
    x := Wrapper.{
        inner = Inner.{ a = 1, b = 2 },
        list = int.[
            1, 2,
            3, 4,
        ],
        call = f(
            1,
            2,
        ),
    };
    value := compute(Options.{ a = 1, b = 2 }, other);
}
