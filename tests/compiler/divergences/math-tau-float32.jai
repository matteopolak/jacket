// `Math.TAU` is the float32 nearest 2*pi, which is exactly twice `Math.PI`.

#import "Basic";
#import "Math";

main :: () {
    pi := PI;
    tau := TAU;
    wide_tau: float64 = TAU64;
    nearest := cast(float32) wide_tau; // the float32 nearest 2*pi

    print("PI = %\n", formatFloat(cast(float64) pi, trailing_width = 10));
    print("TAU = % (want 6.2831854820)\n", formatFloat(cast(float64) tau, trailing_width = 10));
    print("2 * PI = %\n", formatFloat(cast(float64) (2 * pi), trailing_width = 10));
    print("TAU == 2 * PI: % (want true)\n", tau == 2 * pi);
    print("TAU == nearest float32 to TAU64: % (want true)\n", tau == nearest);
    assert(tau == 2 * pi, "TAU is twice PI");
    assert(tau == nearest, "TAU is the float32 nearest 2*pi");
    print("ok\n");
}
