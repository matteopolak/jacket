// A float literal assigned to a float32 rounds to the nearest float32, as `cast(float32)` would.

#import "Basic";

main :: () {
    f: float32 = 724.301127; // more digits than a float32 holds
    d: float64 = 724.301127;
    rounded := cast(float32) d;

    print("f = %, cast(float32) d = % (want equal)\n", f, rounded);
    assert(f == rounded);
    print("ok\n");
}
