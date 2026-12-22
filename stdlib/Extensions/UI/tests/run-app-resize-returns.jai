// test: skip_on(.ANDROID, .WASM, reason = "needs a native window") needs(.DISPLAY, .GPU) serial
// Ours: a window whose size changed and changed back while the GPU held frames goes on drawing
// The engine editor froze after being maximised on Windows: its window stayed marked as waiting to resize, with
// nothing left to resize, and was never drawn again.
#import "Basic";
#import "Extensions/UI";

State :: struct {
    ui: UI_State;
    marked: bool;
}

tick :: (state: *State) {
    // What a size change seen while frames were in flight leaves behind, once the size is what it was again.
    if !state.marked {
        state.ui.windows[0].resize_pending = true;
        state.marked = true;
    }

    // Each frame that is let through draws.
    state.ui.windows[0].must_draw = true;
    after(0.01, handler(state, tick));
}

build :: (state: *State) {
    after(0.05, handler(state, tick));
    label("Keeps drawing");
}

main :: () {
    state: State;
    // Returns only once twenty frames are drawn, so a window that stops drawing never gets here.
    assert(run_app(.{ title = "keeps drawing", width = 240, height = 160, fonts = false, frame_limit = 20 }, *state, build, *state.ui));
    assert(state.marked, "the window was never marked as waiting to resize");
}

//= exit 0
