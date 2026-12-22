// test: skip_on(.ANDROID, .WASM, reason = "needs a native window") needs(.DISPLAY, .GPU) serial
// Ours: run_app releases the window it opened
// A program may go on after `run_app` returns (the engine editor restarts into a new build): the window must be
// gone by then, not left on the screen with nothing running its messages.
#import "Basic";
#import "Extensions/UI";
Lifecycle :: #import "internal/window/lifecycle";
#import "Window_Type";

closed: [..] Window_Type;
opened: Window_Type;

on_closed :: (window: Window_Type) {
    array_add(*closed, window);
}

// Runs once the window exists, so the UI knows it.
build :: (state: *s64) {
    opened = current_ui().native_window;
}

main :: () {
    Lifecycle.listen(on_closed);

    state: s64;

    assert(run_app(.{ title = "closes its window", width = 240, height = 160, fonts = false, frame_limit = 1 }, *state, build));
    assert(opened != INVALID_WINDOW, "the window was not known to the UI");

    found := false;

    for closed if it == opened found = true;

    assert(found, "run_app left its window open (% windows closed)", closed.count);
}

//= exit 0
