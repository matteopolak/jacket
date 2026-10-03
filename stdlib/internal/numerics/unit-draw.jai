// A 32-bit random draw as a `float` in `[0, 1)`.
//
// A float holds 24 bits, so a draw within 128 of the top would round up to exactly 1; those draws give the
// largest float below 1 instead.
below_one :: (draw: u32) -> float {
    scaled := cast(float) draw / 4294967296.0;
    if scaled >= 1 return 0.99999994;

    return scaled;
}
