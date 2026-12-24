// test: only(.MACOS) needs(.DISPLAY) serial
// Reviewed native focus and global key state, with public Event.window identity.
// Run only under the serialized macOS native-runtime lease.
#assert OS == .MACOS, "Input fixture requires macOS AppKit native focus injection";

Input :: #import "Input";
#import "Basic";
#import "Window_Type";

is_down :: (key: Input.Key_Code) -> bool {
    return (Input.input_button_states[cast(u32) key] & .DOWN) != 0;
}

main :: () {
    defer dispose_native_windows();
    first := owned_native_window(200, 140, "Input focus first");

    assert(first != null);
    Input.update_window_events();
    second := owned_native_window(180, 120, "Input focus second");

    assert(second != null && second != first);
    Input.update_window_events();
    key := cast(Input.Key_Code) #char "A";

    // The window becomes key when the application has finished activating, which the run loop does after the call
    // that asked for it. The event can come with any of the next updates, so this waits for it, with a bound.
    native_message(first, "makeKeyWindow");
    gained := false;

    for 1..600 {
        Input.update_window_events();

        if has_window_event(first, .GAINED_FOCUS) {
            gained = true;
            break;
        }

        sleep_milliseconds(5);
    }

    assert(gained);
    assert(Input.input_application_has_focus);
    native_key(first, true);
    Input.update_window_events();
    assert(has_key(first, key, true));
    assert(!has_key(second, key, true));
    assert(is_down(key));
    assert((Input.input_button_states[cast(u32) key] & .START) != 0);
    Input.update_window_events();
    assert(is_down(key));
    assert((Input.input_button_states[cast(u32) key] & .START) == 0);
    native_key(first, false);
    Input.update_window_events();
    assert(has_key(first, key, false));
    assert(!is_down(key));
    assert((Input.input_button_states[cast(u32) key] & .END) != 0);

    // A real focus handover has one key window; no unreviewed owner map.
    native_message(second, "makeKeyWindow");
    Input.update_window_events();
    assert(has_window_event(first, .LOST_FOCUS));
    assert(has_window_event(second, .GAINED_FOCUS));
    assert(Input.input_application_has_focus);

    native_key(second, true);
    Input.update_window_events();
    assert(has_key(second, key, true) && !has_key(first, key, true));
    assert(is_down(key));
    native_key(second, false);
    Input.update_window_events();
    assert(has_key(second, key, false));
    assert(!is_down(key));
    native_message(first, "makeKeyWindow");
    Input.update_window_events();
    assert(has_window_event(second, .LOST_FOCUS));
    assert(has_window_event(first, .GAINED_FOCUS));
    assert(Input.input_application_has_focus);
    close_native_window(second);
    close_native_window(first);
}

#scope_file
#load "support/macos-fixtures.jai";

// Cites: [@arjenwitteveen/jai-midi, examples/keys.jai:86], [@carterhall/ender, main.jai:100], [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 0:03:11]
//= exit 0
