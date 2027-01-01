#import "Basic";

#assert size_of(int) == 8;

// Without the `@AssertsArgument` note, a procedure is not an assertion.
my_assert :: (ok: bool) {}

main :: () {
    x := 3;

    assert(x > 0);
    assert(false, "unreachable");
    assert(x == 3, "x is %", x);
    assert(!false);
    my_assert(true);

    print("%\n", x);
}
