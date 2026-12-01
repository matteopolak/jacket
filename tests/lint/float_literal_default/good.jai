#import "Basic";

HALF :: 0.5;

main :: () {
    a: float = 2.5;
    b: float64 = 2.5;
    c := 0.12345678; // eight significant digits: float64 everywhere
    d := cast(float32) 2.5;
    e := 2;
    f := 0h3f800000; // the bit pattern's width sets the type

    print("% % % % % % %\n", a, b, c, d, e, f, HALF);
}
