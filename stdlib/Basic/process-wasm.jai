// Ends the program now with `status` as its exit code.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:31:18], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:40:15], [@jblow-stream-2025-07-14-compiler-game-programming, 1:02:01]
exit :: (status: s32) {
    Wasi.exit(status);
}

// Pauses the program for at least `milliseconds`.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 3:10:53], [@jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features, 1:41:58], [@jblow-stream-2019-09-04-compiler-programming-this-going-be-stand, 2:05:39]
sleep_milliseconds :: (milliseconds: s32) {
    assert(milliseconds >= 0);
    requested: Wasi.timespec;
    requested.tv_sec = milliseconds / 1000;
    requested.tv_nsec = cast(s64) (milliseconds % 1000) * 1000000;
    Wasi.nanosleep(*requested, null);
}

#scope_file
Wasi :: #import "internal/files/wasi-libc";
