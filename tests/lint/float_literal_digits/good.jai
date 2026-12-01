#import "Basic";

take :: (v: float64) {
    print("%\n", v);
}

main :: () {
    a: float32 = 0.5;
    b: float32 = 16777216.0; // eight significant digits
    c: float32 = cast(float32) 724.301127;
    d: float64 = 724.301127;
    e := 724.301127; // float64 everywhere
    w: float64;
    w = 724.301127;
    take(724.301127);

    print("% % % % % %\n", a, b, c, d, e, w);
}
