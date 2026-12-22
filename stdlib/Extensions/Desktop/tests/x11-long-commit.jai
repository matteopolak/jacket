// test: only(.LINUX) serial
// Ours: one key sequence may commit more text than fits a small buffer, and all of it arrives, both as `Input`'s text
// events and, with text input on, as a composition. Xlib's own input method takes its sequences from `XCOMPOSEFILE`.
#load "../module.jai";
#import "File";
WC :: #import "Window_Creation";
X :: #import "X11";
Locale :: #import "internal/bindings/posix/text";

libc :: #system_library "libc";
setenv :: (name: *u8, value: *u8, overwrite: s32) -> s32 #foreign libc;

KEY_SPARE :: 250;
REPEATS :: 20; // ten characters each: past 128 bytes, within what Xlib reads from a compose file

send_key :: (window: X.Window, keycode: u32, down: bool) {
    display := X.x_global_display;
    event: X.XEvent;

    event.xkey.type = cast(s32) ifx down then X.KeyPress else X.KeyRelease;
    event.xkey.display = display;
    event.xkey.window = window;
    event.xkey.root = X.XDefaultRootWindow(display);
    event.xkey.time = X.CurrentTime;
    event.xkey.keycode = keycode;
    event.xkey.same_screen = 1;

    X.XSendEvent(display, window, 0, ifx down then X.KeyPressMask else X.KeyReleaseMask, *event);
    X.XSync(display, 0);
}

compose :: (window: X.Window) {
    send_key(window, KEY_SPARE, true);
    send_key(window, KEY_SPARE, false);

    code := cast(u32) X.XKeysymToKeycode(X.x_global_display, 0x65);

    send_key(window, code, true);
    send_key(window, code, false);
}

main :: () {
    builder: Basic.String_Builder;

    for 1..REPEATS Basic.append(*builder, "abcdefghij");

    long := Basic.builder_to_string(*builder);

    assert(write_entire_file("long-compose.txt", Basic.tprint("<dead_acute> <e> : \"%\"\n", long)));
    defer file_delete("long-compose.txt");
    setenv("XCOMPOSEFILE", "long-compose.txt", 1);
    setenv("LC_CTYPE", "C.UTF-8", 1);
    Locale.setlocale(Locale.LC_CTYPE, "C.UTF-8"); // a program that composes text sets its locale

    window := WC.create_window(200, 100, "x11 long commit");

    assert(window != WT.INVALID_WINDOW);
    display := X.x_global_display;
    dead := X.KeySym.[0xFE51]; // the dead acute accent, on a spare key

    X.XChangeKeyboardMapping(display, KEY_SPARE, 1, dead.data, 1);
    X.XSync(display, 0);
    mapping := X.XMappingEvent.{ type = X.MappingNotify, display = display, request = X.MappingKeyboard, first_keycode = KEY_SPARE, count = 1 };

    X.XRefreshKeyboardMapping(*mapping);
    update_events();

    compose(window);
    update_events();

    typed := 0;

    for I.events_this_frame if it.type == .TEXT_INPUT typed += 1;

    assert(typed == long.count, Basic.tprint("% of % characters arrived", typed, long.count));

    set_text_input_rect(window, true, 10, 20, 16);
    compose(window);
    update_events();
    assert(composition_events.count == 1 && composition_events[0].commit, "the sequence was not committed");
    assert(composition_events[0].text == long, Basic.tprint("% of % bytes arrived", composition_events[0].text.count, long.count));
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
