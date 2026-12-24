// test: only(.LINUX,.MACOS)
// test: skip_on(mode = .INTERP, reason = "the interpreter reports its own stack overflow")
// Ours: a stack overflow on the thread that installed the crash handler still reaches it.
#import "Basic";
D :: #import "Debug"(USE_GRAPHICS = false);

limit := 0x7fffffff;

descend :: (depth: int) -> int {
    frame: [4096] u8;
    frame[depth & 4095] = 1;

    if depth == limit return 0;

    below := descend(depth + 1);

    // Used after the call, so the frame stays.
    return below + frame[depth & 4095];
}

main :: () {
    D.init();

    D.crash_handler = (trace: [] string) {
        write_string("handler ran\n");
    };

    print("%\n", descend(0));
}

//= stdout
//| handler ran
//= exit 4
