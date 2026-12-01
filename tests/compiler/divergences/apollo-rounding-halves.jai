// Converting an Apollo_Time with rounding rounds half a unit away from zero, so a time and its
// negation round to opposite values.

#import "Basic";

main :: () {
    up, up_ok := to_seconds(milliseconds_to_apollo(1500), DO_ROUNDING = true);
    down, down_ok := to_seconds(milliseconds_to_apollo(-1500), DO_ROUNDING = true);
    half, half_ok := to_seconds(milliseconds_to_apollo(-500), DO_ROUNDING = true);

    print("1.5 s rounds to % (want 2)\n", up);
    print("-1.5 s rounds to % (want -2)\n", down);
    print("-0.5 s rounds to % (want -1)\n", half);
    assert(up_ok && up == 2);
    assert(down_ok && down == -2);
    assert(half_ok && half == -1);
    print("ok\n");
}
