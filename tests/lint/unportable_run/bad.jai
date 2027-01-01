libc :: #library,system "libc";
strtol :: (text: *u8, end: **u8, base: s32) -> s64 #foreign libc;

to_number :: (text: string) -> s64 {
    return strtol(text.data, null, 10);
}

// A `long` has 32 bits in Windows's C library, so it cannot answer for Linux or macOS.
VERSION :: #run to_number("48");

// The answer depends on the target, which `#run,host` would not see.
limit :: () -> s64 {
    if OS == .LINUX return to_number("64");
    return to_number("32");
}

LIMIT :: #run limit();

// Both ways fail somewhere: each target's compile takes its own branch, and both are reported.
kernel32 :: #library,system "kernel32";
CreateWaitableTimerW :: (attributes: *void, manual: s32, name: *u16) -> *void #foreign kernel32;

reachable :: () -> bool {
    #if OS == .WINDOWS {
        return CreateWaitableTimerW(null, 0, null) != null;
    } else {
        return to_number("1") == 1;
    }
}

TIMER :: #run reachable();

main :: () {
    #assert VERSION == VERSION && LIMIT == LIMIT && TIMER == TIMER;
}
