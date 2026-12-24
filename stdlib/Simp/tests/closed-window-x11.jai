// test: only(.LINUX) serial
// Ours: closing a window between or during frames leaves the program running, other windows and textures intact
#import "Basic";
#import "Window_Creation";
#import "Simp";
Desktop :: #import "Extensions/Desktop";

frame :: (window: Window_Type) {
    update_window(window);
    set_render_target(window);
    clear_render_target(0, 0, 0, 1);
    swap_buffers(window);
}

// Whether `texture` still holds the colour it was cleared to.
holds_red :: (texture: *Texture) -> bool {
    reader := pixel_read_begin(texture, .RGBA8);

    assert(reader != null, "pixel_read_begin failed");
    while !pixel_read_is_done(reader) sleep_milliseconds(1);

    bitmap := pixel_read_end(reader);

    return bitmap.data[0] == 255 && bitmap.data[1] == 0;
}

main :: () {
    first := create_window(300, 200, "a");
    second := create_window(300, 200, "b");

    for 1..3 {
        Desktop.update_events();
        frame(first);
        frame(second);
    }

    texture := texture_create_render_target(4, 4, .RGBA8);

    set_render_target(first);
    set_render_target(*texture);
    clear_render_target(1, 0, 0, 1);

    // Closed by something drawn in it, in the middle of its frame.
    set_render_target(second);
    set_shader_for_color();
    immediate_quad(10, 10, 100, 100, .{ 1, 1, 1, 1 });
    Desktop.close_window(second);
    immediate_quad(10, 10, 100, 100, .{ 1, 0, 0, 1 });
    swap_buffers(second);

    // What the next frame may still do with it, after a late resize record.
    update_window(second);
    set_render_target(second);
    clear_render_target(0, 1, 0, 1);
    swap_buffers(second);
    width, height := get_render_dimensions(second);

    assert(width == 0 && height == 0);
    frame(first);
    assert(holds_red(*texture));

    // Closing the last window keeps the textures for the next one.
    set_render_target(first);
    Desktop.close_window(first);
    swap_buffers(first);
    assert(holds_red(*texture));

    third := create_window(300, 200, "c");

    frame(third);
    assert(holds_red(*texture));
    Desktop.close_window(third);
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
