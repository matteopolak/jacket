// values_are_close uses an inclusive absolute bound, and any NaN or matching infinity is not close.
#import "Basic";
M :: #import "Math";
S :: #import "Sloppy_Math";

main :: () {
    zero: float = 0;
    nan := zero / zero;
    inf: float = 1;
    inf /= zero;

    // Close values, absolute difference.
    assert(S.values_are_close(1.0, 1.00005));
    assert(!S.values_are_close(1.0, 1.01));
    assert(!S.values_are_close(nan, nan));
    assert(!S.values_are_close(nan, 0.0));
    assert(!S.values_are_close(inf, inf)); // the difference of two equal infinities is NaN
    assert(!S.values_are_close(inf, -inf));

    // Vector2: every component is compared with the same bound.
    assert(S.values_are_close(M.Vector2.{ 1.0, 2.0 }, M.Vector2.{ 1.0, 2.00005 }));
    assert(!S.values_are_close(M.Vector2.{ 1.0, 2.0 }, M.Vector2.{ 1.0, 3.0 }));
    assert(!S.values_are_close(M.Vector2.{ nan, 0.0 }, M.Vector2.{ nan, 0.0 }));

    // Vector3
    assert(S.values_are_close(M.Vector3.{ 1.0, 2.0, 3.0 }, M.Vector3.{ 1.0, 2.0, 3.00005 }));
    assert(!S.values_are_close(M.Vector3.{ 1.0, 2.0, 3.0 }, M.Vector3.{ 1.0, 2.0, 3.5 }));

    print("ok\n");
}
