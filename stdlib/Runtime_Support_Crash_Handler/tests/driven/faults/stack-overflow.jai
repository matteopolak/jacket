#import "Basic";
R :: #import "internal/runtime/crash-report";

depth :: (n: s64, pad: *s64) -> s64 {
    buffer: [64] s64;
    buffer[n % 64] = n;
    pad.* += buffer[(n + 1) % 64];
    return depth(n + 1, pad) + buffer[n % 64];
}

main :: () {
    R.install_crash_report();
    pad: s64;
    print("%\n", depth(0, *pad));
}
