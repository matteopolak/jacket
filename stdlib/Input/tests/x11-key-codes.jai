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
    keypad_keys();
    non_latin_keys();
    print("ok\n");
}

// The keypad's keys report the codes of the keys they stand for, by Num Lock.
keypad_keys :: () {
    bind_symbols(SPARE_KEY, XK_KP_Enter, XK_KP_Enter);
    press_and_release(SPARE_KEY, 0, 0, .ENTER);

    operators := u64.[XK_KP_Add, XK_KP_Subtract, XK_KP_Multiply, XK_KP_Divide];
    signs := "+-*/";

    for operators {
        bind_symbols(SPARE_KEY, it, it);
        press_and_release(SPARE_KEY, 0, 0, cast(Key_Code) signs[it_index]);
    }

    NUM_LOCK :: Mod2Mask;

    bind_symbols(SPARE_KEY, XK_KP_Home, XK_KP_7);
    press_and_release(SPARE_KEY, NUM_LOCK, NUM_LOCK, cast(Key_Code) #char "7");
    press_and_release(SPARE_KEY, 0, 0, .HOME);
}

// A layout that types other scripts still gives the text, and its keys still have codes.
non_latin_keys :: () {
    // The second layout group types Cyrillic; the first names the key.
    bind_symbols(SPARE_KEY, #char "a", #char "A", XK_Cyrillic_ef, XK_Cyrillic_EF);
    SECOND_GROUP :: 1 << 13;

    text.count = 0;
    press_and_release(SPARE_KEY, SECOND_GROUP, SECOND_GROUP, cast(Key_Code) #char "A");
    assert(text.count == 1 && text[0] == 0x444, "Cyrillic text: %", text);

    // With no Latin layout at all, a key is the one a US keyboard has in that place.
    A_POSITION :: 38;
    original := saved_symbols(A_POSITION);

    defer bind_symbols(A_POSITION, ..original);
    bind_symbols(A_POSITION, XK_Greek_alpha, XK_Greek_ALPHA);
    text.count = 0;
    press_and_release(A_POSITION, 0, 0, cast(Key_Code) #char "A");
    assert(text.count == 1 && text[0] == 0x3b1, "Greek text: %", text);

    // Symbols outside Latin-1 arrive as text too.
    bind_symbols(SPARE_KEY, XK_EuroSign, XK_EuroSign);
    send_key(window, SPARE_KEY, true);
    send_key(window, SPARE_KEY, false);
    text.count = 0;
    codes.count = 0;
    pump(1);

    for 1..20 {
        if text.count break;
        pump(1);
        sleep_milliseconds(5);
    }

    assert(text.count == 1 && text[0] == 0x20ac, "euro text: %", text);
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
