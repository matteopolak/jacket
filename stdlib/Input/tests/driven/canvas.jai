// Run by tools/bindings/test_canvas_input.ts in the browser engine, whose host queued canvas events
// before the program started: a W press, typed text, a click, pointer moves, a wheel notch up, one
// to the left and a focus loss with W still held.
#import "Basic";
#import "Input";
WC :: #import "Window_Creation";
WT :: #import "Window_Type";

main :: () {
    update_window_events();

    for events_this_frame {
        if it.type == {
            case .KEYBOARD; print("key % %\n", cast(u32) it.key_code, it.key_pressed);
            case .TEXT_INPUT; print("text %\n", it.utf32);
            case .MOUSE_WHEEL; print("wheel %\n", it.wheel_delta);
            case .WINDOW; print("focus %\n", it.window_event_type == .GAINED_FOCUS);
            case;
        }
    }

    x, y, _ := WC.get_mouse_pointer_position(WT.INVALID_WINDOW, false);

    print("wheel total % %\n", mouse_wheel_delta.vertical, mouse_wheel_delta.horizontal);
    print("pointer % % moved % %\n", x, y, mouse_delta_x, mouse_delta_y);
    for get_window_resizes() print("resize % %\n", it.width, it.height);

    print("w down %\n", (input_button_states[#char "W"] & .DOWN) != .NONE);
}
