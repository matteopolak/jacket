// test: only(.LINUX,.MACOS)
// `clockid_t` is an enum whose members are the `CLOCK_*` macros of the headers, under both the short name
// (`MONOTONIC`) and the macro's name, and the macros stay constants.
#import "Basic";
P :: #import "POSIX";

main :: () {
    id := P.clockid_t.CLOCK_MONOTONIC;
    first: P.timespec;
    second: P.timespec;

    assert(P.clock_gettime(id, *first) == 0, "the enum member names a clock");
    assert(cast(s32) id == P.CLOCK_MONOTONIC, "the member has the macro's value");
    assert(P.clock_gettime(cast(P.clockid_t) P.CLOCK_MONOTONIC, *second) == 0, "the constant still converts");
    short := P.clockid_t.MONOTONIC;

    assert(short == id, "the short name is the same member");
    assert(P.clock_gettime(.MONOTONIC, *second) == 0, "a member can be written bare");
    assert(P.clockid_t.REALTIME == .CLOCK_REALTIME, "both spellings of another member");
    assert(P.clockid_t.CLOCK_REALTIME != id, "members differ");
    assert(second.tv_sec >= first.tv_sec, "the clock does not run backwards");
    print("ok\n");
}

// Ours: POSIX binding generated from the C library headers
//= stdout
//| ok
