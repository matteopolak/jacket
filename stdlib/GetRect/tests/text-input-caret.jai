// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
// Ours: an active text input draws its cursor and selection, and scrolls text that does not fit to keep the cursor in view
#import "Basic";
#import "Math";
G :: #import "GetRect";

#load "support/test-theme.jai";

BOX :: G.Rect.{ 100, 100, 200, 20 };

theme: G.Text_Input_Theme;
window: type_of(G.Button_State.widget.window);
Font :: type_of(G.default_overall_theme.font.*);
font: Font;
frames: int;
carets, selections: [..] G.Rect;
text_x: s64;

main :: () {
    install_test_baselines();
    procs: G.Draw_Procs;
    procs.immediate_quad = quad;
    procs.prepare_text = prepare;
    procs.draw_prepared_text = draw_text;
    G.ui_init(procs = *procs);
    theme = G.default_overall_theme.text_input_theme;
    font.em_width = 8;
    font.max_ascender = 8;
    font.max_descender = 2;
    theme.font = *font;
    theme.cursor_color = .{ 0.11, 0.22, 0.33, 1 };
    theme.selection_color = .{ 0.44, 0.55, 0.66, 1 };
    state: G.Text_Input_State;

    defer free(state.pre_modification_text);
    defer free(state.last_saved_input);

    // Inactive: neither.
    G.set_input(*state, "hello");
    draw(*state);
    assert(!carets.count && !selections.count);

    // Active: the cursor is after the text, which is still centred.
    state.active = true;
    draw(*state);
    assert(carets.count == 1 && !selections.count, "carets %, selections %", carets, selections);
    assert(text_x == 180 && carets[0].x == 220, "text at %, cursor at %", text_x, carets[0].x);

    G.select_all(*state);
    draw(*state);
    assert(selections.count == 1 && selections[0].x == 180 && selections[0].w == 40, "selection %", selections);

    // Text wider than the box scrolls so that the cursor stays inside it.
    G.set_input(*state, "a long line of text that does not fit in the box");
    G.move_cursor_to_end(*state);
    draw(*state);
    assert(carets[0].x >= BOX.x && carets[0].x + carets[0].w <= BOX.x + BOX.w, "cursor at % is outside the box", carets[0].x);
    assert(text_x < BOX.x, "the text did not scroll: %", text_x);

    G.move_cursor_to_beginning(*state);
    draw(*state);
    assert(text_x >= BOX.x && carets[0].x == cast(float) text_x, "start of the text at %, cursor at %", text_x, carets[0].x);

    // Inactive long text is shown from its start.
    G.move_cursor_to_end(*state);
    state.active = false;
    draw(*state);
    assert(text_x >= BOX.x && text_x < BOX.x + BOX.w, "inactive text starts at %", text_x);
    print("ok\n");
}

draw :: (state: *G.Text_Input_State) {
    frames += 1;
    G.ui_per_frame_update(window, 800, 600, cast(float64) frames);
    carets.count = 0;
    selections.count = 0;
    G.draw(state, BOX, *theme);
}

quad :: (p0: Vector2, p1: Vector2, p2: Vector2, p3: Vector2, color := Vector4.{ 1, 1, 1, 1 }, uv0 := Vector2.{ 0, 0 }, uv1 := Vector2.{ 1, 0 }, uv2 := Vector2.{ 1, 1 }, uv3 := Vector2.{ 0, 1 }) {
    r := G.Rect.{ min(p0.x, p2.x), min(p0.y, p2.y), abs(p2.x - p0.x), abs(p2.y - p0.y) };
    if color.x == theme.cursor_color.x && color.y == theme.cursor_color.y array_add(*carets, r);
    if color.x == theme.selection_color.x && color.y == theme.selection_color.y array_add(*selections, r);
}

prepare :: (font: type_of(G.Label_Theme.font), text: string, effects: type_of(G.Label_Theme.effects) = 0) -> s64 {
    return text.count * 8;
}

draw_text :: (font: type_of(G.Label_Theme.font), x: s64, y: s64, color: Vector4, effects: type_of(G.Label_Theme.effects) = 0) {
    text_x = x;
}

//= stdout
//| ok
//= exit 0
