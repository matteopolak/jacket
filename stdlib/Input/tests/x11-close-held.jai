// test: only(.LINUX) serial
// Ours: keys and buttons held in a window that closes are released, since their releases never arrive
#import "Basic";
#import "Window_Creation";
#import "Input";
Desktop :: #import "Extensions/Desktop";
#load "support/x11-fixtures.jai";

main :: () {
    first := create_window(200, 100, "jaic close held one");
    second := create_window(200, 100, "jaic close held two");
    letter := cast(Key_Code) #char "A";
    escape := Key_Code.ESCAPE;

    send_key(first, XKeysymToKeycode(x_global_display, XK_a), true);
    send_key(second, XKeysymToKeycode(x_global_display, XK_Escape), true);

    for 1..400 {
        update_window_events();
        if (input_button_states[cast(int) letter] & .DOWN) && (input_button_states[cast(int) escape] & .DOWN) break;
        sleep_milliseconds(5);
    }

    assert(input_button_states[cast(int) letter] & .DOWN && input_button_states[cast(int) escape] & .DOWN, "no key presses");

    Desktop.close_window(second);
    update_window_events();

    assert(input_button_states[cast(int) escape] == .END, "the key held in the closed window: %", input_button_states[cast(int) escape]);
    assert(input_button_states[cast(int) letter] == .DOWN, "the key held in the open window: %", input_button_states[cast(int) letter]);
    released := false;
    for events_this_frame if it.type == .KEYBOARD && it.key_code == escape && !it.key_pressed released = it.window == second;

    assert(released, "no release event");
    print("ok\n");
}

#import "X11";

//= stdout
//| ok
//= exit 0
