// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") should_fail("text input capacity exceeded")
#import "Basic";
G :: #import "GetRect";

main :: () {
    state: G.Text_Input_State;
    bytes := alloc_string(state.MAX_BUFFER_SIZE);

    defer free(bytes);
    for *byte: bytes byte.* = 120;

    G.set_input(*state, bytes);
    G.append_text(*state, "a");
    print("capacity assertion missed\n");
}

// Cites: [@jblow-stream-2023-01-31-double-tap-ez-clap, 3:15:05], [@danieltan1517/chess-jai, ui.jai:1205], [@jblow-stream-2021-08-04-harvey-dent-can-we-trust-him, 0:18:29]
//= stdout
//= stderr
