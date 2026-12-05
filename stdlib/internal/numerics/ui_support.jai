#scope_module

// Pieces of the immediate-mode UI that its widgets share and that are not part of its public surface.

// The directions a region scrolls in.
Scroll_Axes :: enum_flags {
    VERTICAL :: 1;
    HORIZONTAL :: 2;
}

// Checks `get_status_flags` can skip.
Hit_Test_Skips :: enum_flags u8 {
    NOTHING :: 0;
    LEFT_CLICK :: 0x1;
    TOOLTIP :: 0x2;
    SCISSOR :: 0x4;
}

// The parts of a subwindow that are drawn.
Subwindow_Parts :: enum_flags {
    TITLE_BAR :: 0x1;
    CLOSE_BUTTON :: 0x2;
    FRINGE :: 0x4;
    VISIBLE_RESIZE_CORNER :: 0x8;
}

// A procedure that makes an `Overall_Theme`.
Theme_Maker :: #type () -> Overall_Theme;

// Removes active widgets that were not called during the previous frame, running their deactivate callbacks.
//
// Called by [ui_per_frame_update].
drop_stale_active_widgets :: () {
    i := 0;
    while i < active_widgets.count {
        w := active_widgets[i];
        if w.last_getrect_frame + 1 < frame_number {
            active_widget_remove(w);
            if w.deactivate_proc != null w.deactivate_proc(w);
        } else i += 1;
    }
}

// Returns `rect` grown by `amount` pixels on its left and right sides.
widen :: (rect: Rect, amount: float) -> Rect {
    grown := rect;
    grown.x -= amount;
    grown.w += amount * 2;
    return grown;
}

// Returns `rect` grown by `amount` pixels on its low-y and high-y sides.
heighten :: (rect: Rect, amount: float) -> Rect {
    grown := rect;
    grown.y -= amount;
    grown.h += amount * 2;
    return grown;
}

// Replaces the surface, frame and text colors of `button_theme` with their RGB inverses.
//
// Alpha and the hover and pressed text colors are not changed.
swap_button_tones :: (button_theme: *Button_Theme) {
    tones: [5] *Vector4 = .[*button_theme.surface_color, *button_theme.surface_color_over, *button_theme.surface_color_down, *button_theme.frame_color, *button_theme.text_color];
    for tone: tones tone.* = invert_rgb(tone.*);
}

// The widget that is being drawn as an occluder.
occluder_in_progress: *Active_Widget;

// Records a copy of `text` as the inert text that [text_input] last saw.
//
// [text_input] compares the text it is given with this to notice that the program changed it while the input
// was inactive.
remember_inert_text :: (state: *Text_Input_State, text: string) {
    free(state.last_inert_text);
    state.last_inert_text = copy_string(text);
}

// Draws a slider's track as a button using the theme's background button theme.
//
// The default for `Slider_Theme.draw_background`.
slider_paint_track :: (r: Rect, theme: *Slider_Theme, state: *Slider_State) {
    core_draw_button(r, "", *state.background, state.background.status, *theme.background, null);
}

// Draws a slider's filled part, or its nub, as a button using the theme's foreground button theme.
//
// The default for `Slider_Theme.draw_foreground`.
slider_paint_fill :: (r_background: Rect, r_foreground: Rect, theme: *Slider_Theme, state: *Slider_State) {
    core_draw_button(r_foreground, "", *state.foreground, state.foreground.status, *theme.foreground, null);
}

// Formats a float slider value as `prefix`, the value with `theme.decimals` decimals, and `suffix`.
//
// Returns a new string that the caller frees. The default for `Slider_Theme.format_text_float`; `mode` is not
// used.
slider_float_label :: (prefix: string, suffix: string, value: float64, theme: *Slider_Theme, state: *Slider_State, mode: Slider_Format_Text_Mode) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    append(*builder, prefix);
    append_decimal(*builder, value, theme.decimals);
    append(*builder, suffix);

    return builder_to_string(*builder);
}

// Formats an integer slider value as `prefix`, the value, and `suffix`.
//
// Returns a new string that the caller frees. The default for `Slider_Theme.format_text_int`; `mode` is not
// used.
slider_int_label :: (prefix: string, suffix: string, value: s64, theme: *Slider_Theme, state: *Slider_State, mode: Slider_Format_Text_Mode) -> string {
    return sprint("%%%", prefix, value, suffix);
}

// Parses typed slider text as a decimal number.
//
// The default for `Slider_Theme.parse_text_float`.
slider_read_float :: (text: string, theme: *Slider_Theme, state: *Slider_State) -> (success: bool, value: float64) {
    return parse_decimal(text);
}

// Parses typed slider text as an integer, allowing trailing spaces.
//
// Returns `success` false when other characters follow the number. The default for
// `Slider_Theme.parse_text_int`.
slider_read_int :: (text: string, theme: *Slider_Theme, state: *Slider_State) -> (success: bool, value: s64) {
    number, parsed, tail := string_to_int(text);
    if !parsed || eat_spaces(tail).count != 0 return false, number;
    return true, number;
}

// Returns whether `event` is a left mouse button press while the pointer is over the input's rectangle;
// stored as the state's `check_for_activation_proc`.
text_field_claims_event :: (widget: *Active_Widget, event: Event) -> bool {
    state := cast(*Text_Input_State) widget;
    return event.type == .KEYBOARD && event.key_code == .MOUSE_BUTTON_LEFT && event.key_pressed != 0 && has_focus(state.rect);
}

// Passes each of `events` to [handle_event] in order; stored as the state's `serial_events_proc`.
text_field_consume_events :: (widget: *Active_Widget, events: [] Event) {
    state := cast(*Text_Input_State) widget;
    for event: events handle_event(state, event);
}

// Returns the disc position for a hue `h` in degrees, a saturation `s` and a value `v`, in the warped layout.
//
// The angle is the hue and the radius is `s` times `v`, with both clamped to 0 through 1.
disc_point_warped :: (h: float, s: float, v: float) -> Vector2 {
    a := h * PI / 180;
    radius := saturate(s) * saturate(v);
    return .{ radius * cos(a), radius * sin(a) };
}

// Returns the disc position for a hue `h` in degrees, a saturation `s` and a value `v`.
//
// In warped mode this is [disc_point_warped]. Otherwise the disc is a square with
// saturation on one axis and value on the other, each mapped from 0 through 1 to -1 through 1, and `h` is
// not used.
disc_point_for_hsv :: (state: *Color_Picker_State, h: float, s: float, v: float) -> Vector2 {
    if state.circle_picker_in_warped_mode return disc_point_warped(h, s, v);
    return .{ 2 * s - 1, 2 * v - 1 };
}

// Makes `hsv` the current color of `state`, with the hue in degrees.
//
// Updates the RGB color and the positions of the hue ring and the saturation-value disc to match. When
// `update_zoom_hue` is true the zoom hue centre follows the new hue.
picker_adopt_hsv :: (state: *Color_Picker_State, hsv: Vector3, update_zoom_hue := true) {
    angle := hsv.x * (PI / 180);

    state.ring_point = .{ cos(angle), sin(angle) };
    state.disc_point = disc_point_for_hsv(state, hsv.x, hsv.y, hsv.z);
    state.current_hsv_color = hsv;
    state.current_rgb_color = hsv_to_rgb(hsv);
    if update_zoom_hue state.zoom_hue_center = hsv.x;
}
