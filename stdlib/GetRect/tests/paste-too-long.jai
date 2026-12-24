// test: only(.LINUX) serial
// Ours: pasting more than a text input holds is refused like typing into a full one, and the program goes on
#import "Basic";
#import "Clipboard";
G :: #import "GetRect";
I :: #import "Input";

main :: () {
    state: G.Text_Input_State;
    bytes := alloc_string(state.MAX_BUFFER_SIZE + 1);

    defer free(bytes);
    for *byte: bytes byte.* = #char "x";

    os_clipboard_set_text(bytes);

    G.set_input(*state, "abc");
    defer free(state.pre_modification_text);
    state.active = true;
    G.select_all(*state);
    G.handle_event(*state, .{ type = .KEYBOARD, key_code = cast(I.Key_Code) #char "V", key_pressed = 1, ctrl_pressed = true });
    assert(state.text == "abc" && state.selection.active, "the refused paste changed the input: '%'", state.text);
    print("ok\n");
}

//= stdout
//| ok
//= stderr
//| GetRect text input: rejected input because capacity was exceeded
//= exit 0
