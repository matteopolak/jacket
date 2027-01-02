# Windows and drawing

Three standard modules make a graphical program: `Window_Creation` opens a window, `Input` reports what the user did and `Simp` draws with OpenGL. The programs open real windows, so they can't run in this page. Each one is a file under `docs/examples/windows/`, which you can save and run with a command such as `jacket run window.jai`.

On Linux the programs need an X11 display (or XWayland) and an OpenGL driver. They also run on Windows and macOS. To build for the web, see [Other targets](other-targets.md). For an interface with buttons, lists and text fields, use [Extensions/UI](../extensions/ui.md), which is built on these modules.

## A window and its loop

```jai fragment program=../examples/windows/window.jai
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
```

`create_window` opens the window and `set_render_target` makes it the place Simp draws. Each turn of the loop is one frame:

1. `update_window_events` collects what happened since the last frame into `events_this_frame`.
2. `clear_render_target` fills the window with a colour, given as red, green, blue and alpha from 0 to 1.
3. `swap_buffers` shows what was drawn. By default it waits for the screen, so the loop runs at the screen's refresh rate.
4. `reset_temporary_storage` frees what the frame allocated with [temporary storage](memory.md).

A `.QUIT` event means the user closed the window. A `.KEYBOARD` event is sent when a key goes down and when it comes up; `key_pressed` tells them apart.

## Shapes

```jai fragment program=../examples/windows/shapes.jai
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
```

Pick a shader before drawing: `set_shader_for_color` for plain shapes. `immediate_quad` takes two opposite corners or four corners, and `immediate_triangle` takes three corners with a colour for each. Calls are collected and sent to the graphics card together, at `swap_buffers` at the latest.

The origin is the bottom left and y grows upwards. Pass `.LEFT_HANDED` to `set_render_target` for the top left with y growing downwards, and `false` to `get_mouse_pointer_position` so that the pointer matches.

## Resizing

```jai fragment program=../examples/windows/shapes.jai
        // After a resize, Simp has to be told the window's new size.
        for get_window_resizes() update_window(it.window);

        width, height := get_render_dimensions(window);
```

Simp keeps the size of each window. `get_window_resizes` lists the windows that changed size this frame, and `update_window` tells Simp. Without it the picture is stretched. Read the size with `get_render_dimensions` and place things from it.

## Keys and the mouse

The arrow keys move a square in this program, and a click leaves a dot under the pointer.

```jai fragment program=../examples/windows/input.jai
        now := seconds_since_init();
        step := cast(float) (now - last) * SPEED;

        last = now;

        move(*state, step);

        if input_button_states[Key_Code.MOUSE_BUTTON_LEFT] & .START {
            x, y, ok := get_mouse_pointer_position(window, true);

            if ok array_add(*state.dots, .{ cast(float) x, cast(float) y });
        }
```

Events report changes. For what is held now, read `input_button_states`, indexed by `Key_Code`, which includes the mouse buttons. `.DOWN` is set while the key is held, `.START` only on the frame it went down and `.END` only on the frame it came up.

```jai fragment program=../examples/windows/input.jai
// Held keys are read from the button states, so movement is smooth whatever the key repeat rate.
move :: (state: *State, step: float) {
    if input_button_states[Key_Code.ARROW_LEFT] & .DOWN state.square.x -= step;
    if input_button_states[Key_Code.ARROW_RIGHT] & .DOWN state.square.x += step;
    if input_button_states[Key_Code.ARROW_DOWN] & .DOWN state.square.y -= step;
    if input_button_states[Key_Code.ARROW_UP] & .DOWN state.square.y += step;
}
```

Multiply speeds by the time the last frame took, so that things move as fast on a 60 Hz screen as on a 144 Hz one. `get_mouse_pointer_position(window, true)` gives the pointer's place in the window with y growing upwards, as Simp draws.

## Pictures and text

```jai fragment program=../examples/windows/text.jai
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
```

The last program takes a font and a picture: `jacket run text.jai -- font.ttf picture.png`. Any TrueType font and any PNG will do.

`load_font` takes a folder, the name of a TrueType file and a height in pixels. `texture_load_from_file` reads PNG, JPEG and other common formats. Both need the window chosen first, and both report failure in their result.

```jai fragment program=../examples/windows/text.jai
        x, y := 40.0, 100.0;

        set_shader_for_images(*picture);
        immediate_quad(.{ x, y }, .{ x + picture.width, y }, .{ x + picture.width, y + picture.height }, .{ x, y + picture.height });

        message := "Hello from Simp";
        // The width in pixels, to centre the line.
        width := prepare_text(font, message);
        window_width, _ := get_render_dimensions(window);

        draw_text(font, (window_width - width) / 2, 40, message);
```

`set_shader_for_images` chooses the texture for the quads that follow. `prepare_text` returns the width of a line, and `draw_text` draws it with its baseline starting at the given point. The text is white unless you pass `draw_text` a colour.

## A complete game

- [`examples/game2d`](../../examples/game2d/README.md): a complete game with these modules, with sound and an asset pack.
- The [API reference](https://jacket.matteopolak.com), for every procedure of `Simp`, `Input` and `Window_Creation`.
