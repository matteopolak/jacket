// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
// Ours: what a click does in places the other tests do not reach, as in a subwindow or a list, or when press and
// release arrive in one frame.
#import "Basic";
#import "Math";
G :: #import "GetRect";

position: Vector2;
drawn: [..] string;
now: float64;

#load "support/test-theme.jai";

window: type_of(G.Button_State.widget.window);

main :: () {
    start();
    button_in_subwindow();
    start();
    dropdown_in_subwindow();
    start();
    close_button();
    start();
    click_within_a_frame();
    start();
    picker_corner();
    start();
    scroll_thumb();
    print("pointer presses ok\n");
}

start :: () {
    procs: G.Draw_Procs;
    procs.get_mouse_pointer_position = (w: type_of(window), right_handed: bool) -> (x: int, y: int, success: bool) {
        return cast(int) position.x, cast(int) position.y, true;
    };

    procs.immediate_quad = (p0: Vector2, p1: Vector2, p2: Vector2, p3: Vector2, color := Vector4.{ 1, 1, 1, 1 }, uv0 := Vector2.{ 0, 0 }, uv1 := Vector2.{ 1, 0 }, uv2 := Vector2.{ 1, 1 }, uv3 := Vector2.{ 0, 1 }) {};
    procs.prepare_text = (font: type_of(G.Label_Theme.font), text: string, effects: type_of(G.Label_Theme.effects) = 0) -> s64 {
        return text.count * 8;
    };

    procs.draw_prepared_text = (font: type_of(G.Label_Theme.font), x: s64, y: s64, color: Vector4, effects: type_of(G.Label_Theme.effects) = 0) {};
    G.ui_init(procs = *procs);
    install_test_baselines();
}

frame :: () {
    now += 1;
    G.ui_per_frame_update(window, 800, 600, now);
}

mouse_button :: (down: bool) {
    G.getrect_handle_event(.{ type = .KEYBOARD, window = window, key_code = .MOUSE_BUTTON_LEFT, key_pressed = ifx down then cast(u32) 1 else cast(u32) 0 });
}

clicks: int;

button_in_subwindow :: () {
    info: G.Subwindow_Info;
    info.rect = .{ 100, 100, 200, 200 };
    info.draw = (state: *G.Subwindow_State, content: G.Rect, user_data: *void) {
        if G.button(.{ 120, 150, 60, 20 }, "inside") clicks += 1;
    };

    position = .{ 140, 160 };

    for 0..4 {
        frame();
        if it == 2 mouse_button(true);
        if it == 3 mouse_button(false);

        G.add_subwindow(*info);
        G.draw_popups();
    }

    assert(clicks == 1, "% clicks reached the button inside the subwindow", clicks);
}

choices := string.["first", "second"];
selected: s32;

// The open list lies over the subwindow it was opened in.
dropdown_in_subwindow :: () {
    info: G.Subwindow_Info;
    info.rect = .{ 100, 100, 300, 300 };
    info.draw = (state: *G.Subwindow_State, content: G.Rect, user_data: *void) {
        G.dropdown(.{ 120, 300, 100, 20 }, choices, *selected);
    };

    step :: (info: *G.Subwindow_Info) {
        frame();
        G.add_subwindow(info);
        G.draw_popups();
    }

    position = .{ 170, 310 };
    step(*info);
    mouse_button(true);
    step(*info);
    mouse_button(false);
    step(*info);
    step(*info);

    // The second choice, below the closed control.
    position = .{ 170, 270 };
    step(*info);
    mouse_button(true);
    step(*info);
    mouse_button(false);
    step(*info);
    assert(selected == 1, "picked %, not the choice under the pointer", selected);
}

close_button :: () {
    info: G.Subwindow_Info;
    info.rect = .{ 100, 100, 200, 200 };
    info.title_text = "window";

    // The right end of the title bar, which is at the top of the window.
    position = .{ 292, 292 };

    for 0..2 {
        frame();
        if it == 1 mouse_button(true);
        G.add_subwindow(*info);
        G.draw_popups();
    }

    mouse_button(false);
    assert(!info.open, "a click on the close button left the window open");
}

click_within_a_frame :: () {
    position = .{ 10, 10 };
    frame();
    mouse_button(true);
    mouse_button(false);

    state: *G.Button_State;

    for 0..2 {
        _, button_state, _ := G.button(.{ 0, 0, 100, 20 }, "button");
        state = button_state;
        frame();
    }

    assert(!state.pressed, "the button stayed pressed");
    assert(!G.is_grabbing(), "the pointer stayed grabbed");
}

picker_corner :: () {
    color := Vector3.{ 1, 0, 0 };

    // Inside the square the circle is drawn in, outside the circle itself.
    position = .{ 14, 45 };

    for 0..4 {
        frame();
        if it == 1 mouse_button(true);
        if it == 2 mouse_button(false);
        G.color_picker(.{ 0, 0, 200, 200 }, *color);
    }

    assert(!G.is_grabbing(), "the picker kept the pointer after a click beside its circle");
}

scroll_thumb :: () {
    scroll: float;

    frame();
    region, content := G.begin_scrollable_region(.{ 0, 0, 100, 300 });

    G.end_scrollable_region(region, 100, -600, *scroll);

    nib := region.nib_state.rect;
    bar := region.bar_rect;

    assert(abs(nib.y + nib.h - (bar.y + bar.h)) < 1, "unscrolled, the thumb is not at the top: % in %", nib, bar);

    // Dragging the thumb to the bottom of the bar scrolls to the end.
    position = .{ nib.x + nib.w / 2, nib.y + nib.h / 2 };

    for 0..2 {
        frame();
        if it == 0 mouse_button(true);
        if it == 1 position.y = bar.y;

        region, content = G.begin_scrollable_region(.{ 0, 0, 100, 300 });
        G.end_scrollable_region(region, 100, -600, *scroll);
    }

    mouse_button(false);
    assert(scroll > 0, "dragging the thumb down did not scroll: %", scroll);
}

//= stdout
//| pointer presses ok
