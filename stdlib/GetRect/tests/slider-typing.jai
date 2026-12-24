// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
// Ours: typing a slider's value leaves the widgets drawn after it usable, and ends when another input takes over
#import "Basic";
#import "Math";
#import "Input";
G :: #import "GetRect";

#load "support/test-theme.jai";

window: type_of(G.Button_State.widget.window);
frames: int;
pointer: Vector2;
value: float = 5;
slider_theme: G.Slider_Theme;

main :: () {
    install_test_baselines();
    procs: G.Draw_Procs;
    procs.immediate_quad = quad;
    procs.get_mouse_pointer_position = mouse;
    procs.prepare_text = prepare;
    procs.draw_prepared_text = draw_text;
    G.ui_init(procs = *procs);
    slider_theme = G.default_overall_theme.slider_theme;
    slider_theme.text_editable = true;

    pointer = .{ 10, 310 };
    frame();
    key(.MOUSE_BUTTON_RIGHT, true);
    frame();
    key(.MOUSE_BUTTON_RIGHT, false);
    frame();

    // The button drawn after the slider still takes a click.
    pointer = .{ 10, 210 };
    key(.MOUSE_BUTTON_LEFT, true);
    pressed, typed := frame();

    assert(pressed, "the button after the slider did not see the click");
    key(.MOUSE_BUTTON_LEFT, false);
    frame();

    // Clicking another text input moves the typing there, and it stays there.
    pointer = .{ 10, 110 };
    key(.MOUSE_BUTTON_LEFT, true);
    frame();
    key(.MOUSE_BUTTON_LEFT, false);
    frame();
    G.getrect_handle_event(.{ type = .TEXT_INPUT, window = window, utf32 = #char "z" });
    pressed, typed = frame();
    assert(typed == "z", "the other input holds '%'", typed);
    // Enter still sets the value.
    pointer = .{ 10, 310 };
    key(.MOUSE_BUTTON_RIGHT, true);
    frame();
    key(.MOUSE_BUTTON_RIGHT, false);
    frame();
    key(cast(Key_Code) #char "A", true);
    frame();
    G.getrect_handle_event(.{ type = .KEYBOARD, window = window, key_code = cast(Key_Code) #char "A", key_pressed = 1, ctrl_pressed = true });
    G.getrect_handle_event(.{ type = .TEXT_INPUT, window = window, utf32 = #char "8" });
    key(.ENTER, true);
    frame();
    assert(value == 8, "the typed value was not applied: %", value);
    print("ok\n");
}

frame :: () -> (pressed: bool, typed: string) {
    frames += 1;
    G.ui_per_frame_update(window, 800, 600, cast(float64) frames);
    G.slider(.{ 0, 300, 200, 20 }, *value, 0.0, 10.0, 1.0, *slider_theme);
    pressed := G.button(.{ 0, 200, 200, 20 }, "button", null);
    _, typed := G.text_input(.{ 0, 100, 200, 20 }, "", null);

    return pressed, typed;
}

key :: (code: Key_Code, down: bool) {
    G.getrect_handle_event(.{ type = .KEYBOARD, window = window, key_code = code, key_pressed = ifx down then cast(u32) 1 else 0 });
}

mouse :: (w: type_of(G.Button_State.widget.window), right_handed: bool) -> (x: int, y: int, success: bool) {
    return cast(int) pointer.x, cast(int) pointer.y, true;
}

quad :: (p0: Vector2, p1: Vector2, p2: Vector2, p3: Vector2, color := Vector4.{ 1, 1, 1, 1 }, uv0 := Vector2.{ 0, 0 }, uv1 := Vector2.{ 1, 0 }, uv2 := Vector2.{ 1, 1 }, uv3 := Vector2.{ 0, 1 }) {}

prepare :: (font: type_of(G.Label_Theme.font), text: string, effects: type_of(G.Label_Theme.effects) = 0) -> s64 {
    return text.count * 8;
}

draw_text :: (font: type_of(G.Label_Theme.font), x: s64, y: s64, color: Vector4, effects: type_of(G.Label_Theme.effects) = 0) {}

//= stdout
//| ok
//= exit 0
