// A 32-bit random draw as a `float` in `[0, 1)`.
//
// A float holds 24 bits, so a draw within 128 of the top would round up to exactly 1; those draws give the
// largest float below 1 instead.
below_one :: (draw: u32) -> float {
    scaled := cast(float) draw / 4294967296.0;
    if scaled >= 1 return 0.99999994;

    return scaled;
}

// The point `r` of the way from `min` to `max`, with `r` in `[0, 1]`, kept inside the range. The bounds can be in
// either order.
between :: inline (min: float, max: float, r: float) -> float {
    span := max - min;
    value := min + span * r;

    // Finite bounds can be further apart than a `float` reaches. Weighing each bound then stays in range.
    if span - span != 0 && min - min == 0 && max - max == 0 value = min * (1 - r) + max * r;

    // Rounding can land a hair outside the range.
    low := ifx min <= max then min else max;
    high := ifx min <= max then max else min;

    if value < low return low;
    if value > high return high;

    return value;
}
