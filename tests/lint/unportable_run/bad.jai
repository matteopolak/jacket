libc :: #library,system "libc";
fopen :: (path: *u8, mode: *u8) -> *void #foreign libc;
fclose :: (file: *void) -> s32 #foreign libc;

exists :: (path: string) -> bool {
    file := fopen(path.data, "r".data);
    if file fclose(file);
    return file != null;
}

// Windows cannot open the file with the target's C library when it builds for Linux or macOS.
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
