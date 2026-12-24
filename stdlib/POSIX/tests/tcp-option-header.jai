// test: only(.LINUX,.MACOS)
// The timestamp option as RFC 7323 appendix A sends it: two one-byte fillers, then its kind and its length, each in a byte.
#import "Basic";
#import "POSIX";

main :: () {
    assert(TCPOPT_TSTAMP_HDR == 0x0101_080a, "%", formatInt(TCPOPT_TSTAMP_HDR, base = 16));
}

// Ours: a value the header computes with shifts
//= exit 0
