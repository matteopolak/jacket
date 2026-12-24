// Key events sent to a window of the test's own, on a key code whose symbols the test sets.
#import "X11";

// A key code that no real keyboard uses, so that the test can give it symbols without disturbing other keys.
SPARE_KEY :: 251;

// Gives `keycode` these symbols: the first layout group unshifted and shifted, then the second.
bind_symbols :: (keycode: u32, symbols: ..u64) {
    padded: [4] u64;
    for symbols padded[it_index] = it;

    // A single group repeats as the second one, so a pair is sent as two symbols.
    XChangeKeyboardMapping(x_global_display, cast(s32) keycode, cast(s32) symbols.count, padded.data, 1);
    XSync(x_global_display, False);
}

saved_symbols :: (keycode: u32) -> [4] u64 {
    saved: [4] u64;
    count: s32;
    symbols := XGetKeyboardMapping(x_global_display, cast(u8) keycode, 1, *count);

    for 0..3 if it < count saved[it] = symbols[it];

    XFree(symbols);

    return saved;
}

send_key :: (window: Window, keycode: u32, down: bool, state: u32 = 0) {
    event: XEvent;
    event.xkey.type = cast(s32) ifx down then KeyPress else KeyRelease;
    event.xkey.display = x_global_display;
    event.xkey.window = window;
    event.xkey.root = XDefaultRootWindow(x_global_display);
    event.xkey.keycode = keycode;
    event.xkey.state = state;
    event.xkey.same_screen = True;
    XSendEvent(x_global_display, window, True, ifx down then KeyPressMask else KeyReleaseMask, *event);
    XSync(x_global_display, False);
}
