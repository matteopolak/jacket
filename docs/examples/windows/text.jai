// Draws a picture from a file and a line of text over it.
//
//     text <font.ttf> <picture.png>
#import "Basic";
#import "Input";
#import "Simp";
#import "String";
#import "Window_Creation";

main :: () {
    arguments := get_command_line_arguments();

    if arguments.count != 3 {
        log_error("Usage: text <font.ttf> <picture.png>");
        exit(1);
    }

    window := create_window(640, 480, "Text and pictures");

    set_render_target(window);

    // Load fonts and textures after the window is chosen: they live on its graphics context.
    folder := path_strip_filename(arguments[1]);
    font := load_font(ifx folder else "./", path_filename(arguments[1]), 32);
    picture: Texture;

    if !font || !texture_load_from_file(*picture, arguments[2]) {
        log_error("Cannot load the font or the picture");
        exit(1);
    }

    quit := false;

    while !quit {
        update_window_events();

        for events_this_frame if it.type == .QUIT quit = true;

        clear_render_target(0.1, 0.12, 0.18, 1);

        x, y := 40.0, 100.0;

        set_shader_for_images(*picture);
        immediate_quad(.{ x, y }, .{ x + picture.width, y }, .{ x + picture.width, y + picture.height }, .{ x, y + picture.height });

        message := "Hello from Simp";
        // The width in pixels, to centre the line.
        width := prepare_text(font, message);
        window_width, _ := get_render_dimensions(window);

        draw_text(font, (window_width - width) / 2, 40, message);
        swap_buffers(window);
        reset_temporary_storage();
    }
}
