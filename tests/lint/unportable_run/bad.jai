libc :: #library,system "libc";
access :: (path: *u8, mode: s32) -> s32 #foreign libc;

exists :: (path: string) -> bool {
    return access(path.data, 0) == 0;
}

// Windows cannot ask with the target's C library when it builds for Linux or macOS.
FOUND :: #run exists("version.txt");

// The answer depends on the target, which `#run,host` would not see.
marked :: () -> bool {
    if OS == .LINUX return exists("marker.linux");
    return exists("marker");
}

MARKED :: #run marked();

// Both ways fail somewhere: each target's compile takes its own branch, and both are reported.
kernel32 :: #library,system "kernel32";
CreateWaitableTimerW :: (attributes: *void, manual: s32, name: *u16) -> *void #foreign kernel32;

reachable :: () -> bool {
    #if OS == .WINDOWS {
        return CreateWaitableTimerW(null, 0, null) != null;
    } else {
        return exists("timer");
    }
}

TIMER :: #run reachable();

main :: () {
    #assert FOUND == FOUND && MARKED == MARKED && TIMER == TIMER;
}
