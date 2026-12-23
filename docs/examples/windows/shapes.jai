// Rectangles, triangles and colours in a window that can be resized.
#import "Basic";
#import "Input";
#import "Math";
#import "Simp";
#import "Window_Creation";

main :: () {
    window := create_window(640, 480, "Shapes");

    set_render_target(window);

    quit := false;

    while !quit {
        update_window_events();

        for events_this_frame if it.type == .QUIT quit = true;

        // After a resize, Simp has to be told the window's new size.
        for get_window_resizes() update_window(it.window);

        width, height := get_render_dimensions(window);

        clear_render_target(0.1, 0.12, 0.18, 1);
        draw_scene(width, height, cast(float) seconds_since_init());
        swap_buffers(window);
        reset_temporary_storage();
    }
}

draw_scene :: (width: s32, height: s32, time: float) {
    // Coordinates are pixels. (0, 0) is the bottom left and y grows upwards.
    set_shader_for_color(enable_blend = true);
    immediate_quad(20, 20, width - 20.0, 80, .{ 0.25, 0.3, 0.4, 1 });

    // Four corners, anticlockwise from the bottom left.
    immediate_quad(.{ 60, 140 }, .{ 220, 120 }, .{ 240, 300 }, .{ 80, 260 }, .{ 0.9, 0.4, 0.2, 1 });

    // One colour for each corner.
    centre := Vector3.{ width * 0.65, height * 0.55, 0 };
    corner :: (centre: Vector3, angle: float) -> Vector3 {
        return centre + Vector3.{ cos(angle), sin(angle), 0 } * 120;
    }

    immediate_triangle(
        corner(centre, time), corner(centre, time + TAU / 3), corner(centre, time + 2 * TAU / 3),
        .{ 1, 0, 0, 1 }, .{ 0, 1, 0, 1 }, .{ 0, 0, 1, 1 });

    // Alpha below 1 shows what is behind, because blending is on.
    immediate_quad(150, 200, 330, 380, .{ 1, 1, 1, 0.25 });
}
