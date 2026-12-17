// test: only(.WINDOWS)
// The performance counter functions take a pointer to a 64-bit integer, as public code passes one.
#import "Basic";
W :: #import "Windows";

main :: () {
    frequency, first, second: s64;

    assert(W.QueryPerformanceFrequency(*frequency) != 0 && frequency > 0, "the counter has a frequency");
    assert(W.QueryPerformanceCounter(*first) != 0 && first > 0, "the counter is read");
    assert(W.QueryPerformanceCounter(*second) != 0 && second >= first, "the counter does not go back");
}

// Ours: Windows binding generated from the headers and metadata
//= exit 0
