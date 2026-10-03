counter_to_words :: (counter: s64, frequency: s64) -> (low: u64, high: s64, success: bool) {
    if counter < 0 || frequency <= 0 return 0, 0, false;

    high, low := B.multiply_64bits_with_overflow(cast(u64) counter, FEMTOSECONDS_PER_SECOND);
    quotient_low, quotient_high, _ := Wide.divide_wide_by_word(high, low, cast(u64) frequency);

    return quotient_low, cast(s64) quotient_high, true;
}

#scope_file
B :: #import "Basic";
Wide :: #import "internal/time/wide-division";

FEMTOSECONDS_PER_SECOND :: 1000000000000000;
