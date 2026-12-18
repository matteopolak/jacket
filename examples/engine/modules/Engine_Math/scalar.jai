// Deterministic scalar functions. Each works in float64 with only basic arithmetic and rounds once
// to float32 at the end, so the result is the same bits on every target.

// Sine of `x` radians, identical on every target.
//
// ```jai
// assert(abs(dsin(PI / 2) - 1) < 0.000001);
// assert(dsin(0) == 0);
// ```
dsin :: (x: float) -> float {
    s, _ := dsincos64(x);
    return cast(float) s;
}

// Cosine of `x` radians, identical on every target.
//
// ```jai
// assert(abs(dcos(PI) + 1) < 0.000001);
// ```
dcos :: (x: float) -> float {
    _, c := dsincos64(x);
    return cast(float) c;
}

// Sine and cosine of `x` radians together, identical on every target.
//
// ```jai
// s, c := dsincos(0.5);
// assert(abs(s * s + c * c - 1) < 0.000001);
// ```
dsincos :: (x: float) -> sine: float, cosine: float {
    s, c := dsincos64(x);
    return cast(float) s, cast(float) c;
}

// Sine and cosine in float64. Reduces `x` by multiples of PI/2 (in two parts, so the reduction is
// exact for the angles a game uses) and evaluates Taylor polynomials on [-PI/4, PI/4].
dsincos64 :: (x: float64) -> sine: float64, cosine: float64 {
    PIO2_HI :: 1.57079632673412561417;
    PIO2_LO :: 6.07710050650619224932e-11;
    TWO_OVER_PI :: 0.63661977236758134308;

    k := floor(x * TWO_OVER_PI + 0.5);
    r := (x - k * PIO2_HI) - k * PIO2_LO;
    z := r * r;

    // sin(r) = r - r^3/3! + r^5/5! ...; cos(r) = 1 - r^2/2! + r^4/4! ...
    s := r * (1 + z * (-1.0 / 6 + z * (1.0 / 120 + z * (-1.0 / 5040 + z * (1.0 / 362880 + z * (-1.0 / 39916800 + z * (1.0 / 6227020800 + z * (-1.0 / 1307674368000))))))));
    c := 1 + z * (-0.5 + z * (1.0 / 24 + z * (-1.0 / 720 + z * (1.0 / 40320 + z * (-1.0 / 3628800 + z * (1.0 / 479001600 + z * (-1.0 / 87178291200 + z * (1.0 / 20922789888000))))))));

    quadrant := (cast(s64) k) & 3;

    if quadrant == {
        case 0; return s, c;
        case 1; return c, -s;
        case 2; return -s, -c;
        case; return -c, s;
    }
}

// The angle of the point (`x`, `y`) from the positive x axis, in (-PI, PI], identical on every
// target.
//
// ```jai
// assert(abs(datan2(1, 1) - PI / 4) < 0.000001);
// assert(abs(datan2(1, -1) - 3 * PI / 4) < 0.000001);
// ```
datan2 :: (y: float, x: float) -> float {
    return cast(float) datan2_64(y, x);
}

// `datan2` in float64.
datan2_64 :: (y: float64, x: float64) -> float64 {
    PI_64 :: 3.14159265358979323846;

    if x == 0 {
        if y > 0 return PI_64 / 2;
        if y < 0 return -PI_64 / 2;
        return 0;
    }

    a := datan64(y / x);

    if x < 0 {
        if y >= 0 return a + PI_64;
        return a - PI_64;
    }

    return a;
}

// Arc tangent in float64, after Cephes' atan: three ranges and a rational approximation.
datan64 :: (value: float64) -> float64 {
    PI_64 :: 3.14159265358979323846;
    T3P8 :: 2.41421356237309504880;
    MOREBITS :: 6.123233995736765886130e-17;

    x := value;
    negative := x < 0;

    if negative x = -x;

    y: float64;
    flag := 0;

    if x > T3P8 {
        y = PI_64 / 2;
        flag = 1;
        x = -1 / x;
    } else if x > 0.66 {
        y = PI_64 / 4;
        flag = 2;
        x = (x - 1) / (x + 1);
    }

    z := x * x;
    p := ((((-8.750608600031904122785e-1 * z - 1.615753718733365076637e1) * z - 7.500855792314704667340e1) * z - 1.228866684490136173410e2) * z - 6.485021904942025371773e1);
    q := (((((z + 2.485846490142306297962e1) * z + 1.650270098316988542046e2) * z + 4.328810604912902668951e2) * z + 4.853903996359136964868e2) * z + 1.945506571482613964425e2);

    z = z * p / q;
    z = x * z + x;

    if flag == 2 z += 0.5 * MOREBITS;
    else if flag == 1 z += MOREBITS;

    y += z;

    if negative return -y;

    return y;
}

// Arc cosine, clamped to [-1, 1] first, identical on every target.
//
// ```jai
// assert(abs(dacos(0) - PI / 2) < 0.000001);
// assert(dacos(2) == 0);
// ```
dacos :: (x: float) -> float {
    c := clamp(cast(float64) x, -1, 1);
    return cast(float) datan2_64(sqrt(1 - c * c), c);
}

// Arc sine, clamped to [-1, 1] first, identical on every target.
//
// ```jai
// assert(abs(dasin(1) - PI / 2) < 0.000001);
// ```
dasin :: (x: float) -> float {
    c := clamp(cast(float64) x, -1, 1);
    return cast(float) datan2_64(c, sqrt(1 - c * c));
}

// `value` moved towards `target` by at most `step`.
//
// ```jai
// assert(move_towards(0, 10, 3) == 3);
// assert(move_towards(9, 10, 3) == 10);
// ```
move_towards :: (value: float, target: float, step: float) -> float {
    if value < target return min(value + step, target);
    return max(value - step, target);
}

// `x` wrapped into [-PI, PI).
//
// ```jai
// assert(abs(wrap_angle(3 * PI) + PI) < 0.0001);
// ```
wrap_angle :: (x: float) -> float {
    return x - TAU * floor((x + PI) / TAU);
}

// The next power of two at or above `x` (1 for zero).
//
// ```jai
// assert(next_power_of_two(5) == 8 && next_power_of_two(8) == 8);
// ```
next_power_of_two :: (x: s64) -> s64 {
    p: s64 = 1;
    while p < x p <<= 1;
    return p;
}

// A small, fast, deterministic random number generator (xorshift64*). Seed it with anything but
// zero; the same seed gives the same sequence everywhere.
//
// ```jai
// a := Prng.{ state = 7 };
// b := Prng.{ state = 7 };
// assert(next_u32(*a) == next_u32(*b));
// ```
Prng :: struct {
    state: u64 = 0x9E37_79B9_7F4A_7C15;
}

// The next 32 random bits.
next_u32 :: (rng: *Prng) -> u32 {
    x := rng.state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    rng.state = x;

    return cast(u32) ((x * 0x2545_F491_4F6C_DD1D) >> 32);
}

// A random float in [0, 1).
//
// ```jai
// rng: Prng;
// f := next_float(*rng);
// assert(f >= 0 && f < 1);
// ```
next_float :: (rng: *Prng) -> float {
    return cast(float) (next_u32(rng) >> 8) / cast(float) (1 << 24);
}

// A random float in [`low`, `high`).
next_range :: (rng: *Prng, low: float, high: float) -> float {
    return low + (high - low) * next_float(rng);
}

// A random integer in [`low`, `high`].
next_int :: (rng: *Prng, low: int, high: int) -> int {
    span := cast(u64) (high - low + 1);
    return low + cast(int) (cast(u64) next_u32(rng) % span);
}
