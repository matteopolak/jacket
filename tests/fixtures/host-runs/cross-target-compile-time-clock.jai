// A plain `#run` of a cross build reads the monotonic clock with the target's clock identifiers.
#import "Basic";

#run {
    first := current_time_monotonic();
    second := current_time_monotonic();
    assert(first != APOLLO_TIME_INVALID && second != APOLLO_TIME_INVALID, "the clock query failed");
    assert(compare_apollo_times(second, first) >= 0, "the clock went backwards");
}

main :: () {}
