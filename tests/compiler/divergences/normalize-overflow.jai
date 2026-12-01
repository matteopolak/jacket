// normalize gives a unit vector for any finite nonzero input, even when its squared length
// overflows float32.

#import "Basic";
#import "Math";

main :: () {
    v := normalize(Vector2.{ 1.0e30, 1.0e30 }); // x*x + y*y is 2e60, past the float32 range
    bx := (cast(*u32) *v.x).*;
    not_nan := (bx & 0x7fffffff) <= 0x7f800000;
    x_ok := v.x > 0.70 && v.x < 0.71;
    y_ok := v.y > 0.70 && v.y < 0.71;

    print("v = (%, %) (want about 0.7071 each)\n", v.x, v.y);
    print("x is not NaN: % (want true)\n", not_nan);
    print("x in (0.70, 0.71): % (want true)\n", x_ok);
    print("y in (0.70, 0.71): % (want true)\n", y_ok);
    assert(not_nan);
    assert(x_ok);
    assert(y_ok);
    print("ok\n");
}
