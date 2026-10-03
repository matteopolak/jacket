// The quotient of the 128-bit value `high:low` and a nonzero 64-bit `divisor`, as `high` and `low` words again, and what
// is left over.
divide_wide_by_word :: (high: u64, low: u64, divisor: u64) -> (low: u64, high: u64, remainder: u64) #no_aoc {
    quotient_high := high / divisor;
    rest := high - quotient_high * divisor;
    quotient_low: u64;
    bit := 64;

    // Bring the bits of `low` into `rest` one at a time, subtracting the divisor whenever it fits.
    while bit > 0 {
        bit -= 1;
        overflowed := (rest >> 63) != 0;

        rest = (rest << 1) | ((low >> bit) & 1);

        if overflowed || rest >= divisor {
            rest -= divisor;
            quotient_low |= (cast(u64) 1) << bit;
        }
    }

    return quotient_low, quotient_high, rest;
}
