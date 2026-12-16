multiply_64bits_with_overflow :: (a: u64, b: u64) -> (high: u64, low: u64) #intrinsic;

#program_export "high_unsigned"
high_unsigned :: (a: u64, b: u64) -> u64 #c_call {
    high := multiply_64bits_with_overflow(a, b);
    return high;
}

#program_export "low_unsigned"
low_unsigned :: (a: u64, b: u64) -> u64 #c_call {
    _, low := multiply_64bits_with_overflow(a, b);
    return low;
}

main :: () {}
