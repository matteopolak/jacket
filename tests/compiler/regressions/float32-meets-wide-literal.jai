// A `float32` operand meeting an untyped float literal stays `float32`, whatever the literal's
// digits; only a literal outside the `float32` exponent range widens the operation to `float64`,
// for variables and for constants alike.
// rules: num.22
#import "Basic";
#import "Math";

CUTOFF: float : 70.0 / 44100.0;
K: float : cast(float) (CUTOFF / (CUTOFF + 0.1591549431));

main :: () {
    x: float = 1;
    y := x + 0.1591549431;

    assert(type_of(y) == float32);
    s := 0.1591549431 + x;

    assert(type_of(s) == float32);
    big := x + 1.0e39;

    assert(type_of(big) == float64);
    v := max(x, 10 ^ -40);

    assert(v == 1);
    assert(max(0.0, x) == 1 && type_of(max(0.0, x)) == float32);
    assert(K > 0.00987 && K < 0.00988);
    print("ok\n");
}
