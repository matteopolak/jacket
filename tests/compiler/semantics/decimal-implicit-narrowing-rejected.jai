// A required-float64 constant cannot narrow implicitly, including through its name.
PI_LONG :: 3.14159265358979;

main :: () {
    value: float32 = PI_LONG;
}
// Cites: [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:49], [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2, 2:20:29]
