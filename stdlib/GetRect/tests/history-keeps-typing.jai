// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
// Ours: the down arrow in a text input that shows no history entry keeps what was typed.
#import "Basic";
#import "Input";
G :: #import "GetRect";

down :: Event.{ type = .KEYBOARD, key_code = .ARROW_DOWN, key_pressed = 1 };
up :: Event.{ type = .KEYBOARD, key_code = .ARROW_UP, key_pressed = 1 };

main :: () {
    state: G.Text_Input_State;

    G.set_input(*state, "hello");
    G.activate(*state);
    G.append_text(*state, " world");
    G.handle_event(*state, down);
    assert(state.text == "hello world", "%", state.text);

    // With history: up shows the entry, down brings the typed text back, and a second down keeps it.
    G.press_enter(*state);
    G.set_input(*state, "draft");
    G.activate(*state);
    state.command_history_index = state.command_history.count;
    G.handle_event(*state, up);
    assert(state.text == "hello world", "%", state.text);
    G.handle_event(*state, down);
    assert(state.text == "draft", "%", state.text);
    G.append_text(*state, "!");
    G.handle_event(*state, down);
    assert(state.text == "draft!", "%", state.text);
    print("ok\n");
}

//= stdout
//| ok
