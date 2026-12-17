// A polymorphic struct given equal `[] T` arguments is one type, however often the argument is
// written: the instance is chosen by what the view holds, not by where a copy of it was stored.
#import "Basic";

Named :: struct(names: [] string) {
    value: int;
}

Sized :: struct(N: int, sizes: [] int) {
    total: int;
}

AXES :: string.["x", "y"];

through :: (n: Named(AXES)) -> int {
    return n.value;
}

main :: () {
    a: Named(AXES);
    b: Named(AXES);
    c: Named(.["x", "y"]);

    a.value = 3;
    b = a;
    c = b;
    assert(type_of(a) == type_of(b) && type_of(b) == type_of(c));
    assert(through(c) == 3);

    d: Sized(2, .[1, 2]);
    e: Sized(2, int.[1, 2]);

    d = e;
    assert(type_of(d) == type_of(e));

    other: Named(.["x", "z"]);
    shorter: Named(.["x"]);

    assert(type_of(other) != type_of(a));
    assert(type_of(shorter) != type_of(a));
    assert(type_of(Sized(2, .[1, 3])) != type_of(d));
}
// Cites: [@jblow-stream-2019-01-29-compiler-programming-4, 0:14:51], [@jblow-2017-10-05-compiler-debugging-2, 1:07:44]
