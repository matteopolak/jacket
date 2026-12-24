// A negative whole power is the inverse of the positive one, rounded once, down to the smallest numbers.
#import "Basic";
#import "Math";

main :: () {
    ten: float64 = 10;

    assert(pow(ten, -5) == 1.0e-5);
    assert(pow(ten, -22) == 1.0e-22);
    assert(pow(cast(float64) 3, -3) == 1.0 / 27.0);
    assert(pow(cast(float64) -2, -3) == -0.125);

    // The positive powers of these are out of range, and the results are not.
    assert(pow(cast(float64) 2, -1074) == 4.9406564584124654e-324);
    assert(pow(cast(float64) 2, -1075) == 0);
    assert(pow(cast(float64) 0.5, -1023) == 8.98846567431158e307);
    assert(isinf(pow(cast(float64) 0.5, -1024)));
    assert(isinf(pow(cast(float64) 0, -3)));
    assert(pow(FLOAT64_INFINITY, -2) == 0);

    print("ok\n");
}

// Ours: checks the rounding of our own `pow`
