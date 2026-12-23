// Opens a window and keeps it one colour until it is closed or Escape is pressed.
#import "Basic";
#import "Input";
#import "Simp";
#import "Window_Creation";

main :: () {
    window := create_window(640, 480, "A window");

    set_render_target(window);

    quit := false;

    while !quit {
        update_window_events();

        for events_this_frame {
            if it.type == .QUIT quit = true;
            if it.type == .KEYBOARD && it.key_pressed && it.key_code == .ESCAPE quit = true;
        }

        clear_render_target(0.1, 0.12, 0.18, 1);
        swap_buffers(window);
        reset_temporary_storage();
    }
}
