// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
// Ours: input fed before or after ui_per_frame_update reaches that frame's widgets, and only that one
#import "Basic";
#import "Math";
#import "Input";
G :: #import "GetRect";

window: type_of(G.Button_State.widget.window);
frames: int;
scrolled: float = 50;

#load "support/test-theme.jai";

main :: () {
    install_test_baselines();
    procs: G.Draw_Procs;
    procs.immediate_quad = quad;
    procs.get_mouse_pointer_position = mouse;
    procs.prepare_text = prepare;
    procs.draw_prepared_text = draw_text;
    G.ui_init(procs = *procs);

    // The order the module documents: events, then the frame update, then the widgets.
    assert(!frame());
    click();
    wheel(-120);
    key(.ESCAPE, true);
    assert(frame(), "a click fed before the frame update was lost");
    once := scrolled;

    assert(once > 50, "the wheel fed before the frame update was lost: %", scrolled);
    assert(escape_pressed, "a key fed before the frame update was lost");

    key(.ESCAPE, false);
    assert(!frame(), "the click was seen by a second frame");
    assert(scrolled == once && !escape_pressed, "input was seen by a second frame: %", scrolled);

    // Events every frame: each one is seen once.
    click();
    assert(frame());
    click();
    assert(frame());
    assert(!frame());

    // The update first, then the events.
    update();
    click();
    wheel(-120);
    assert(widgets() && scrolled == once + (once - 50));
    twice := scrolled;

    update();
    assert(!widgets() && scrolled == twice, "the click or the wheel outlived its frame: %", scrolled);
    print("ok\n");
}

escape_pressed: bool;

update :: () {
    frames += 1;
    G.ui_per_frame_update(window, 800, 600, cast(float64) frames);
}

widgets :: () -> bool {
    theme: G.Scrollable_Region_Theme;
    theme.mouse_wheel_increment = 0.01;
    state := G.begin_scrollable_region(.{ 0, 0, 100, 300 }, *theme, identifier = 1);

    G.end_scrollable_region(state, 100, -400, *scrolled);
    escape_pressed = (G.ui_get_button_state(.ESCAPE) & .START) != 0;

    return G.button(.{ 0, 200, 100, 20 }, "button", null);
}

frame :: () -> bool {
    update();
    return widgets();
}

click :: () {
    key(.MOUSE_BUTTON_LEFT, true);
    key(.MOUSE_BUTTON_LEFT, false);
}

key :: (code: Key_Code, down: bool) {
    G.getrect_handle_event(.{ type = .KEYBOARD, window = window, key_code = code, key_pressed = ifx down then cast(u32) 1 else 0 });
}

wheel :: (delta: s32) {
    G.getrect_handle_event(.{ type = .MOUSE_WHEEL, window = window, key_code = .MOUSE_WHEEL_DOWN, wheel_delta = delta, typical_wheel_delta = 120 });
}

mouse :: (w: type_of(G.Button_State.widget.window), right_handed: bool) -> (x: int, y: int, success: bool) {
    return 50, 210, true;
}

quad :: (p0: Vector2, p1: Vector2, p2: Vector2, p3: Vector2, color := Vector4.{ 1, 1, 1, 1 }, uv0 := Vector2.{ 0, 0 }, uv1 := Vector2.{ 1, 0 }, uv2 := Vector2.{ 1, 1 }, uv3 := Vector2.{ 0, 1 }) {}

prepare :: (font: type_of(G.Label_Theme.font), text: string, effects: type_of(G.Label_Theme.effects) = 0) -> s64 {
    return text.count * 8;
}

draw_text :: (font: type_of(G.Label_Theme.font), x: s64, y: s64, color: Vector4, effects: type_of(G.Label_Theme.effects) = 0) {}

//= stdout
//| ok
//= exit 0
