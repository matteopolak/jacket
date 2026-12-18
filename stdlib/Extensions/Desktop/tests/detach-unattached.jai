// test: only(.MACOS) serial
// Ours: detaching text input from a handle that never had it attached sends it no message, so a handle that is not
// a live window (a test's stand-in) is safe, and detaching twice is too.
#load "../module.jai";
WC :: #import "Window_Creation";

main :: () {
    detach_text_input(cast(WC.Window_Type) 1001);

    begin_desktop_events();
    window := WC.create_window(320, 200, "Detach test", 50, 100);

    assert(window != null);
    defer close_window(window);
    view := result_message(window, "contentView", *void);
    original := object_get_class(view);

    detach_text_input(window);
    assert(object_get_class(view) == original);
    set_text_input_rect(window, true, 20, 40, 16);
    assert(object_get_class(view) != original);
    detach_text_input(window);
    detach_text_input(window);
    assert(object_get_class(view) == original);
    assert(text_windows.count == 0);
}

//= exit 0
