// test: only(.WINDOWS) serial
// Ours: Simp draws into a minimized window
// A minimized window has no drawing area (its client rectangle is empty). A program that keeps drawing
// and calls `update_window` after the resize notification must not fail, and drawing again after the
// restore uses the real size.
#import "Basic";
#import "Window_Creation";
#import "Input";
#import "Simp";
Desktop :: #import "Extensions/Desktop";

frame :: (window: Window_Type) {
    update_window_events();
    update_window(window);
    set_render_target(window, .LEFT_HANDED);
    clear_render_target(0.1, 0.2, 0.3, 1);
    set_shader_for_color(true);
    immediate_quad(10, 10, 100, 100, .{ 1, 1, 0, 1 });
    swap_buffers(window);
}

main :: () {
    window := create_window(320, 200, "minimized");

    assert(window != WT.INVALID_WINDOW);
    frame(window);

    Desktop.window_action(window, .MINIMIZE);

    for 1..5 {
        sleep_milliseconds(40);
        frame(window);
    }

    // Brings the window back, maximized.
    Desktop.window_action(window, .TOGGLE_MAXIMIZE);

    for 1..5 {
        sleep_milliseconds(40);
        frame(window);
    }

    width, height := get_render_dimensions(window);

    assert(width > 0 && height > 0, "the restored window has no drawing area: %x%", width, height);
}

//= exit 0
