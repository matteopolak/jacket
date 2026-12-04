W :: #import "Windows";

kernel32 :: #system_library "kernel32";
close_handle :: (handle: *void) -> s32 #foreign kernel32 "CloseHandle"; @FreesArgument

// CloseHandle gives the handle up even when it returns zero, so closing it again is a second release.
failed_close :: (handle: *void) {
    if close_handle(handle) != 0 return;
    if W.GetThreadId(handle) == 0 return;
    if close_handle(handle) != 0 return;
}

main :: () {}
