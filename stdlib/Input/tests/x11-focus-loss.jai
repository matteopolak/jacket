// test: only(.LINUX) serial
// Ours: losing the focus releases held keys and leaves gamepad buttons, which the keyboard focus does not affect
#import "Basic";
#import "Window_Creation";
#import "Input";
#load "support/x11-fixtures.jai";

main :: () {
    window := create_window(200, 100, "jaic focus loss");
    key := cast(Key_Code) #char "A";
    pad := Key_Code.GAMEPAD_0_BEGIN;
    last := Key_Code.GAMEPAD_3_END;

    input_button_states[cast(int) key] = .DOWN;
    input_button_states[cast(int) pad] = .DOWN;
    input_button_states[cast(int) last] = .DOWN;

    event: XEvent;
    event.xfocus.type = FocusOut;
    event.xfocus.window = window;
    XSendEvent(x_global_display, window, True, FocusChangeMask, *event);
    XSync(x_global_display, False);

    released: [..] Key_Code;
    lost := false;

    for 1..400 {
        update_window_events();

        for events_this_frame if it.window == window {
            if it.type == .WINDOW && it.window_event_type == .LOST_FOCUS lost = true;
            if it.type == .KEYBOARD && !it.key_pressed array_add(*released, it.key_code);
        }

        if lost break;

        sleep_milliseconds(5);
    }

    assert(lost, "no focus event");
    assert(released.count == 1 && released[0] == key, "released %", released);
    assert(input_button_states[cast(int) pad] == .DOWN && input_button_states[cast(int) last] == .DOWN, "a gamepad button was released");
    print("ok\n");
}

#import "X11";

//= stdout
//| ok
//= exit 0
