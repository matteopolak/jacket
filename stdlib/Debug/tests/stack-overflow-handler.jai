// test: only(.LINUX,.MACOS)
// test: skip_on(mode = .INTERP, reason = "the interpreter reports its own stack overflow")
// Ours: a stack overflow on the thread that installed the crash handler still reaches it.
#import "Basic";
D :: #import "Debug"(USE_GRAPHICS = false);

limit := 0x7fffffff;

// Each call gets a pointer into its caller's frame, so an optimized build can't turn the calls into a loop.
descend :: (depth: int, above: *u8) -> int {
    frame: [4096] u8;
    frame[depth & 4095] = above.* + 1;

    if depth == limit return 0;

    below := descend(depth + 1, *frame[depth & 4095]);

    // Used after the call, so the frame stays.
    return below + frame[depth & 4095];
}

main :: () {
    D.init();

    D.crash_handler = (trace: [] string) {
        write_string("handler ran\n");
    };

    first: u8;

    print("%\n", descend(0, *first));
}

//= stdout
//| handler ran
//= exit 4
