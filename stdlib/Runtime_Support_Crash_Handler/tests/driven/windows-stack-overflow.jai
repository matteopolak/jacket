#import "Basic";

// Each frame hands its buffer to a foreign call. Without that, the optimizer
// is free to turn this recursion into a loop that never overflows anything.
depth :: (n: s64, pad: *s64) -> s64 {
    buffer: [64] s64;

    Win.QueryPerformanceCounter(cast(*Win.LARGE_INTEGER) *buffer[n % 64]);
    buffer[n % 64] += n;
    pad.* += buffer[(n + 1) % 64];

    return depth(n + 1, pad) + buffer[n % 64];
}

main :: () {
    Win.SetErrorMode(Win.GetErrorMode() | 2);
    pad: s64;
    print("recursion unexpectedly returned %\n", depth(0, *pad));
}

#scope_file
Win :: #import "Windows";
