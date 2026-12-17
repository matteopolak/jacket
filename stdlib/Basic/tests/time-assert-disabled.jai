// test: only(.LINUX,.MACOS)
B :: #import "Basic";
Off :: #import "Basic"()(ENABLE_ASSERT = false);
P :: #import "POSIX";

main :: () {
    before: P.timespec;
    after: P.timespec;

    status := P.clock_gettime(cast(P.clockid_t) P.CLOCK_MONOTONIC, *before);

    B.assert(status == 0);
    monotonic := Off.current_time_monotonic();

    status = P.clock_gettime(cast(P.clockid_t) P.CLOCK_MONOTONIC, *after);
    B.assert(status == 0);
    lower := Off.seconds_to_apollo(before.tv_sec);
    upper := Off.seconds_to_apollo(after.tv_sec + 1);

    B.assert(Off.compare_apollo_times(monotonic, lower) >= 0);
    B.assert(Off.compare_apollo_times(monotonic, upper) < 0);
    B.print("ok\n");
}

// Cites: [@arjenwitteveen/jai-midi, platforms/linux.jai:400], [@colinbellino/jai-code-hot-reloading-example, app_loader.jai:63]
//= stdout
//| ok
//= stderr
