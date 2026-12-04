// Ends the program now with `status` as its exit code.
// Sources: [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:51:02]
exit :: (status: s32) {
    Wasi.exit(status);
}

// Pauses the program for at least `milliseconds`.
sleep_milliseconds :: (milliseconds: s32) {
    assert(milliseconds >= 0);
    requested: Wasi.timespec;
    requested.tv_sec = milliseconds / 1000;
    requested.tv_nsec = cast(s64) (milliseconds % 1000) * 1000000;
    Wasi.nanosleep(*requested, null);
}

#scope_file
Wasi :: #import "internal/files/wasi-libc";
