// A program that imports both Linear and Math, Math first (the examples' tutorials do), calls the
// shared scalar names without qualifying them. None is ambiguous, and each gives the same answer
// whichever module a call is found in. `with-math-last.jai` has the imports the other way round.
#import "Basic";
#import "Math";
#import "Extensions/Linear";
#import "Extensions/Testing";

shared_names_resolve_and_agree_when_math_is_first :: () {
    x: float32 = -2.5;
    y: float64 = 0.75;

    expect(abs(x) == 2.5 && abs(y) == 0.75 && abs(-3) == 3, "abs");
    expect(approx_equal(sin(x), -0.5984721, 1.0e-6) && approx_equal(cos(y), 0.7316889, 1.0e-6), "sin and cos");
    expect(approx_equal(sqrt(y), 0.8660254037844386, 1.0e-15) && floor(y) == 0 && ceil(y) == 1, "sqrt, floor and ceil");
    expect(approx_equal(atan2(x, 1.0), -1.1902899, 1.0e-6) && approx_equal(exp(x), 0.082085, 1.0e-6), "atan2 and exp");
    expect(pow(y, 2) == 0.5625 && log(1.0) == 0, "pow and log");
    expect(min(x, 1.0) == x && max(x, 1.0) == 1 && clamp(7, 0, 3) == 3, "min, max and clamp");
    expect(mix(x, 1.0, 0.5) == -0.75 && mix(y, 2.0, 0.5) == 1.375 && recip(y) == 1 / y && recip(x) == -0.4, "scalar mix and recip");
    expect(mix(Vec2.ZERO, Vec2.ONE, 0.5) == Vec2.{ 0.5, 0.5 } && recip(Vec2.{ 2, 4 }) == Vec2.{ 0.5, 0.25 }, "vector mix and recip");
    pi, tau := PI, TAU;

    expect(pi == 0h40490FDB && tau == 0h40C90FDB && PI64 == 0h400921FB54442D18, "constants");
} @test

vector_forms_still_resolve_when_math_is_first :: () {
    expect(abs(Vec2.{ -1, 2 }) == Vec2.{ 1, 2 } && min(Vec2.{ 1, 5 }, Vec2.{ 3, 2 }) == Vec2.{ 1, 2 }, "Linear vectors");
    expect(clamp(Vec2.{ 5, -1 }, 0, 2) == Vec2.{ 2, 0 } && floor(Vec3.{ 1.5, -1.5, 2 }) == Vec3.{ 1, -2, 2 }, "clamp and floor");
    expect(abs(xy(-1, 2)) == xy(1, 2) && min(xy(1, 5), xy(3, 2)) == xy(1, 2), "Math vectors");
} @test
