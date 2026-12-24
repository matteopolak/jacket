// test: only(.LINUX) serial
// Ours: a key reports the same code from press to release whatever the modifiers do, the code of its unshifted symbol
#import "Basic";
#import "Window_Creation";
#import "Input";
#load "support/x11-fixtures.jai";

window: Window_Type;
codes: [..] Key_Code;
text: [..] u32;

main :: () {
    window = create_window(200, 100, "jaic key codes");
    saved := saved_symbols(SPARE_KEY);

    defer bind_symbols(SPARE_KEY, ..saved);

    // Shift pressed or released while the key is held does not leave it held.
    bind_symbols(SPARE_KEY, #char "1", #char "!");
    press_and_release(SPARE_KEY, ShiftMask, 0, cast(Key_Code) #char "1");
    press_and_release(SPARE_KEY, 0, ShiftMask, cast(Key_Code) #char "1");
    assert(text.count && text[0] == #char "!", "shifted text: %", text);

    // A number row whose unshifted symbols are punctuation still gives digits.
    bind_symbols(SPARE_KEY, #char "&", #char "1");
    press_and_release(SPARE_KEY, 0, 0, cast(Key_Code) #char "1");

    // Shift+Tab is the Tab key.
    bind_symbols(SPARE_KEY, XK_Tab, XK_ISO_Left_Tab);
    press_and_release(SPARE_KEY, ShiftMask, ShiftMask, .TAB);
    print("ok\n");
}

press_and_release :: (keycode: u32, down_state: u32, up_state: u32, expected: Key_Code) {
    send_key(window, keycode, true, down_state);
    pump(1);
    send_key(window, keycode, false, up_state);
    pump(2);
    assert(codes.count == 2 && codes[0] == expected && codes[1] == expected, "expected % twice, got %", expected, codes);
    for input_button_states assert(!(it & .DOWN), "% is still held", cast(Key_Code) it_index);

    codes.count = 0;
}

// Runs the event pump until `count` key events have arrived.
pump :: (count: int) {
    for 1..400 {
        update_window_events();

        for events_this_frame if it.window == window {
            if it.type == .KEYBOARD array_add(*codes, it.key_code);
            if it.type == .TEXT_INPUT array_add(*text, it.utf32);
        }

        if codes.count >= count return;

        sleep_milliseconds(5);
    }
}

#import "X11";

//= stdout
//| ok
//= exit 0
