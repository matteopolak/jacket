#import "Basic";

take :: (v: float64) {
    print("%\n", v);
}

main :: () {
    a: float32 = 0.5;
    b: float32 = 1.1;
    c: float32 = 16777216.0;
    d: float64 = 724.301127;
    e := 3.25;
    w: float64;
    w = 724.301127;
    take(724.301127);
    print("% % % % % %\n", a, b, c, d, e, w);
}
