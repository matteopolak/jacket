// A float literal written without a leading zero still parses after `cast(...)`, also when the
// cast has flags.
#import "Basic";

main :: () {
    x := cast(float) .5 * 2;

    assert(x == 1);
    print("%\n", x);

    assert(cast(float64) .25 == 0.25);
    assert(cast,no_check(float64) .25 == 0.25);
    assert(cast,trunc,no_check(float64) .25 == 0.25);
}
