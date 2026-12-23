// Arrow keys move a square; a click leaves a dot where the pointer is.
#import "Basic";
#import "Input";
#import "Math";
#import "Simp";
#import "Window_Creation";

SPEED :: 300.0; // pixels per second

State :: struct {
    square := Vector2.{ 320, 240 };
    dots: [..] Vector2;
}

main :: () {
    window := create_window(640, 480, "Input");

    set_render_target(window);

    state: State;
    last := seconds_since_init();
    quit := false;

    while !quit {
        update_window_events();

        for events_this_frame if it.type == .QUIT quit = true;

        now := seconds_since_init();
        step := cast(float) (now - last) * SPEED;

        last = now;

        move(*state, step);

        if input_button_states[Key_Code.MOUSE_BUTTON_LEFT] & .START {
            x, y, ok := get_mouse_pointer_position(window, true);

            if ok array_add(*state.dots, .{ cast(float) x, cast(float) y });
        }

        draw(state);
        swap_buffers(window);
        reset_temporary_storage();
    }
}

// Held keys are read from the button states, so movement is smooth whatever the key repeat rate.
move :: (state: *State, step: float) {
    if input_button_states[Key_Code.ARROW_LEFT] & .DOWN state.square.x -= step;
    if input_button_states[Key_Code.ARROW_RIGHT] & .DOWN state.square.x += step;
    if input_button_states[Key_Code.ARROW_DOWN] & .DOWN state.square.y -= step;
    if input_button_states[Key_Code.ARROW_UP] & .DOWN state.square.y += step;
}

draw :: (state: State) {
    clear_render_target(0.1, 0.12, 0.18, 1);
    set_shader_for_color();

    p := state.square;

    immediate_quad(p.x - 20, p.y - 20, p.x + 20, p.y + 20, .{ 0.9, 0.4, 0.2, 1 });

    for state.dots immediate_quad(it.x - 4, it.y - 4, it.x + 4, it.y + 4, .{ 1, 1, 1, 1 });
}
