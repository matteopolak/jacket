// test: only(.LINUX)
// Composition through the input method Xlib provides on its own. Keys are sent to the window the way a server would send
// them, so the whole path runs: filter, composition and the event for the program.
#load "../module.jai";
WC :: #import "Window_Creation";
X :: #import "X11";

KEY_SPARE :: 250;

send_key :: (window: X.Window, keycode: u32, down: bool, state: u32 = 0) {
    display := X.x_global_display;
    event: X.XEvent;

    event.xkey.type = cast(s32) ifx down then X.KeyPress else X.KeyRelease;
    event.xkey.display = display;
    event.xkey.window = window;
    event.xkey.root = X.XDefaultRootWindow(display);
    event.xkey.time = X.CurrentTime;
    event.xkey.state = state;
    event.xkey.keycode = keycode;
    event.xkey.same_screen = 1;

    X.XSendEvent(display, window, 0, ifx down then X.KeyPressMask else X.KeyReleaseMask, *event);
    X.XSync(display, 0);
}

tap :: (window: X.Window, symbol: u64, state: u32 = 0) {
    code := cast(u32) X.XKeysymToKeycode(X.x_global_display, symbol);

    assert(code != 0, "the keyboard has no key for %", symbol);
    send_key(window, code, true, state);
    send_key(window, code, false, state);
}

main :: () {
    window := WC.create_window(200, 100, "x11 text");

    assert(window != WT.INVALID_WINDOW);
    display := X.x_global_display;

    // A spare key that types the dead acute accent, so a compose sequence can be sent.
    dead := X.KeySym.[0xFE51];

    X.XChangeKeyboardMapping(display, KEY_SPARE, 1, dead.data, 1);
    X.XSync(display, 0);
    mapping := X.XMappingEvent.{ type = X.MappingNotify, display = display, request = X.MappingKeyboard, first_keycode = KEY_SPARE, count = 1 };

    X.XRefreshKeyboardMapping(*mapping);

    // Without the service, typed text still reaches Input as before.
    update_events();
    tap(window, 0x61);
    update_events();
    text_inputs := 0;
    for I.events_this_frame if it.type == .TEXT_INPUT && it.utf32 == 0x61 text_inputs += 1;

    assert(text_inputs == 1 && composition_events.count == 0);

    // With it, a typed letter is committed text, and Input does not also see it.
    set_text_input_rect(window, true, 10, 20, 16);
    assert(text_input_active(window));
    tap(window, 0x61);
    update_events();
    assert(composition_events.count == 1 && composition_events[0].commit && composition_events[0].text == "a");
    assert(composition_events[0].window == window);

    for I.events_this_frame assert(it.type != .TEXT_INPUT, "the letter is not also text input");

    // A dead key followed by a letter composes one character, committed once the sequence ends.
    send_key(window, KEY_SPARE, true);
    send_key(window, KEY_SPARE, false);
    tap(window, 0x65);
    update_events();
    assert(composition_events.count == 1 && composition_events[0].commit && composition_events[0].text == "é");

    // Keys that carry no text, or are shortcuts, stay with Input.
    tap(window, 0xFF08); // BackSpace
    update_events();
    assert(composition_events.count == 0);
    backspace := false;
    for I.events_this_frame if it.type == .KEYBOARD && it.key_code == .BACKSPACE backspace = true;

    assert(backspace);
    tap(window, 0x61, X.ControlMask);
    update_events();
    assert(composition_events.count == 0);

    // Turned off, the window is back to plain input, and closing releases the service.
    set_text_input_rect(window, false, 0, 0, 0);
    tap(window, 0x61);
    update_events();
    assert(composition_events.count == 0);
    close_window(window);
    assert(!text_input_active(window));
}

//= exit 0
