// How many colors the color picker keeps in its stash.
// Sources: [@jblow-stream-2022-03-12-ui-situation, 1:55:38], [@jblow-stream-2022-03-12-ui-situation, 1:55:38]
MAX_STASHED_COLORS :: 10;
// The smallest difference that the editors treat as a change.
// Sources: [@loochio/jeng7, src/engine.jai:423], [@loochio/ez, src/engine.jai:608]
EPSILON :: 0.0001;

// Sets both the color that Revert restores and the current color of `state` to `rgb`.
// Sources: [@katajisto/trueno, src/ui/autoedit.jai:163]
set_original_and_current_color_rgb :: (state: *Color_Picker_State, rgb: Vector3) {
    state.original_rgb_color = rgb;
    picker_adopt_hsv(state, rgb_to_hsv(rgb));
}

// Sets the current color of `state` to `rgb`.
//
// With `update_hsv` the HSV color is recomputed from `rgb` through `picker_adopt_hsv`, using
// `maintain_h` as the hue when it is finite. With `update_disc_point` false the disc position stays where it
// was. The `theme` parameter is unused; it keeps the public GetRect signature.
// Sources: [@jblow-stream-2022-03-12-ui-situation, 1:55:33], [@jblow-stream-2022-01-28-getrect, 2:04:16], [@jblow-stream-2021-08-26-juicing-2, 1:22:56]
set_current_color_rgb :: (state: *Color_Picker_State, theme: *Color_Picker_Theme, rgb: Vector3, update_hsv := true, maintain_h := FLOAT32_INFINITY, update_disc_point := true) {
    state.current_rgb_color = rgb;

    if update_hsv {
        hsv := rgb_to_hsv(rgb);
        if !isinf(maintain_h) hsv.x = maintain_h;

        saved := state.disc_point;

        picker_adopt_hsv(state, hsv);
        if !update_disc_point state.disc_point = saved;
    }
}

// Returns the position in the picker's disc that stands for `rgb`.
//
// See `disc_point_for_hsv`.
// Sources: [@jblow-stream-2022-01-28-getrect, 2:04:16], [@jblow-stream-2022-01-28-getrect, 2:04:16]
backsolve_disc_point_from_rgb :: (state: *Color_Picker_State, rgb: Vector3) -> Vector2 {
    hsv := rgb_to_hsv(rgb);
    return disc_point_for_hsv(state, hsv.x, hsv.y, hsv.z);
}

// Returns `hsv` as an opaque RGBA color, with the hue in degrees.
// Sources: [@jblow-stream-2022-03-12-ui-situation, 1:55:33], [@jblow-stream-2022-03-12-ui-situation, 1:55:33]
hsv_to_argb :: (hsv: Vector3) -> Vector4 {
    return xyzw(hsv_to_rgb(hsv), 1);
}

// Draws a color picker in `r` and returns what the user did this frame.
//
// The picker has a hue ring with a saturation-value disc, HSV sliders, RGB sliders and typed-number fields,
// a stash of up to `MAX_STASHED_COLORS` colors where the oldest is dropped when it is full, and Apply and
// Revert buttons. The state is found from the call location `loc` and `identifier`. A null `theme` selects
// the default theme.
//
// `input_and_output_color_rgb` is read only when the state is created, to set the starting color. It is
// written with the current color when Apply is pressed, and with the original color when Revert is pressed.
//
// Returns:
// - applied: true on the frame Apply was pressed.
// - still_dragging: true while the user is dragging in the ring or the disc.
// - state: the picker's state.
// Sources: [@gmoshkin/dotfiles, jai/valheim-map.jai:535], [@katajisto/trueno, src/ui/autoedit.jai:160]
color_picker :: (r: Rect, input_and_output_color_rgb: *Vector3, theme: *Color_Picker_Theme = null, identifier: s64 = 0, loc := #caller_location) -> (applied: bool, still_dragging: bool, state: *Color_Picker_State) {
    if theme == null theme = *default_overall_theme.color_picker_theme;

    created: bool;
    state, created = find_or_create_state(Color_Picker_State, get_hash(loc, identifier));
    if created {
        set_original_and_current_color_rgb(state, input_and_output_color_rgb.*);
        state.color_pick_mode = theme.starting_color_pick_mode;
        for c: theme.initial_stashed_colors array_add(*state.stashed_colors, c);
    }

    rounded_rectangle(r, theme.background.shape, theme.background.color, theme.background.frame_color);
    content := shrink(r, min(r.w, r.h) * theme.horizontal_padding);
    controls, body := cut_bottom(content, content.h * 0.15);
    modes, area := cut_top(body, body.h * 0.12);
    names: [4] string = .["Circle", "HSV", "RGB", "Text"];

    for name, i: names {
        choice := Rect.{ modes.x + modes.w * cast(float) i / 4, modes.y, modes.w / 4, modes.h };
        pressed := button(choice, name, *theme.mode_switch_button_theme, child_id(loc, identifier, cast(u64) (100 + i)), loc);
        if pressed state.color_pick_mode = cast(Color_Pick_Mode) i;
    }

    stash, main_area := cut_right(area, area.w * theme.stashed_color_width);

    area = main_area;
    stash_button, stash_colors := cut_top(stash, stash.h / 11);
    stash_pressed := button(stash_button, "+", *theme.stash_button_theme, child_id(loc, identifier, 120), loc);

    if stash_pressed {
        if state.stashed_colors.count >= MAX_STASHED_COLORS array_ordered_remove_by_index(*state.stashed_colors, 0);
        array_add(*state.stashed_colors, state.current_rgb_color);
    }

    for color, i: state.stashed_colors {
        cell := Rect.{ stash_colors.x, stash_colors.y + stash_colors.h * cast(float) i / MAX_STASHED_COLORS, stash_colors.w, stash_colors.h / MAX_STASHED_COLORS };
        t := theme.stash_button_theme;
        t.surface_color = xyzw(color, 1);
        pressed := button(cell, "", *t, child_id(loc, identifier, cast(u64) (130 + i)), loc);
        if pressed picker_adopt_hsv(state, rgb_to_hsv(color));
    }

    if state.color_pick_mode != .HSV_CIRCLE {
        values := state.current_hsv_color;
        if state.color_pick_mode == .RGB_SLIDERS || state.color_pick_mode == .TYPE_INS values = state.current_rgb_color;

        changed := false;

        for i: 0..2 {
            row := Rect.{ area.x, area.y + area.h * cast(float) i / 3, area.w, area.h / 3 };
            high: float = 1;
            low: float = 0;

            if state.color_pick_mode == .HSV_SLIDERS && i == 0 {
                high = theme.slider_hue_max;
                low = theme.slider_hue_min;
            }

            if state.color_pick_mode == .TYPE_INS {
                input_theme: Number_Input_Theme;
                input_theme.text_input_theme = theme.type_ins_input_theme.text_input_theme;
                if number_input(row, "", *values.component[i], low, high, *input_theme, child_id(loc, identifier, cast(u64) (180 + i)), loc) changed = true;
            } else {
                modified := slider(row, *values.component[i], low, high, 0.01, *default_overall_theme.slider_theme, identifier = child_id(loc, identifier, cast(u64) (150 + i)), loc = loc);
                if modified changed = true;
            }
        }

        if changed {
            if state.color_pick_mode == .HSV_SLIDERS picker_adopt_hsv(state, values);
            else set_current_color_rgb(state, theme, values);
        }
    } else {
        center := Vector2.{ area.x + area.w / 2, area.y + area.h / 2 };
        outer := min(area.w, area.h) * theme.outer_circle_diameter / 2;
        inner := outer * theme.inner_circle_diameter;
        status := get_status_flags(area, *state.widget);
        down := (ui_get_button_state(.MOUSE_BUTTON_LEFT) & .DOWN) != 0;
        radial := distance(mouse_position, center);

        if (status & .PRESSED) != 0 {
            if radial >= inner && radial <= outer state.dragging_in_ring = true;
            else if radial < inner state.dragging_in_disc = true;

            // Only a drag holds the pointer: beside the circle there is nothing to hold, or to let go of.
            if state.dragging_in_ring || state.dragging_in_disc active_widget_add(*state.widget, true);

            click_consumed = true;
        }

        if state.dragging_in_ring {
            if !down {
                state.dragging_in_ring = false;
                active_widget_remove(*state.widget);
            } else {
                delta := mouse_position - center;
                hsv := state.current_hsv_color;
                hsv.x = fmod_cycling(atan2(delta.y, delta.x) * 180 / PI, 360.0);
                picker_adopt_hsv(state, hsv);
            }
        }

        disc := Rect.{ center.x - inner * 0.7, center.y - inner * 0.7, inner * 1.4, inner * 1.4 };

        if state.dragging_in_disc {
            if !down {
                state.dragging_in_disc = false;
                active_widget_remove(*state.widget);
            } else {
                hsv := state.current_hsv_color;
                hsv.y = saturate((mouse_position.x - disc.x) / disc.w);
                hsv.z = saturate((mouse_position.y - disc.y) / disc.h);
                picker_adopt_hsv(state, hsv, false);
            }
        }

        if draw_procs.immediate_quad != null {
            for segment: 0..63 {
                a := cast(float) segment * TAU / 64;
                b := cast(float) (segment + 1) * TAU / 64;
                p := center + xy(cos(a), sin(a)) * inner;
                q := center + xy(cos(a), sin(a)) * outer;
                r1 := center + xy(cos(b), sin(b)) * outer;
                s := center + xy(cos(b), sin(b)) * inner;
                color := hsv_to_argb(.{ a * 180 / PI, 1, 1 });

                #if LEFT_HANDED draw_procs.immediate_quad(p, s, r1, q, color);
                else draw_procs.immediate_quad(p, q, r1, s, color);
            }

            cells :: 16;
            for x: 0..cells - 1 for y : 0..cells - 1 {
                cell := Rect.{ disc.x + disc.w * cast(float) x / cells, disc.y + disc.h * cast(float) y / cells, disc.w / cells, disc.h / cells };
                a, b, c, d := get_quad(cell);
                color := hsv_to_argb(.{ state.current_hsv_color.x, cast(float) x / (cells - 1), cast(float) y / (cells - 1) });
                draw_procs.immediate_quad(a, b, c, d, color);
            }
        }
    }

    apply_rect, revert_rect := cut_left(controls, controls.w / 2);
    pressed := button(apply_rect, theme.apply_string, *theme.apply_and_revert_button_theme, child_id(loc, identifier, 1), loc);

    applied = pressed;

    if pressed {
        input_and_output_color_rgb.* = state.current_rgb_color;
        state.original_rgb_color = state.current_rgb_color;
    }

    revert := button(revert_rect, theme.revert_string, *theme.apply_and_revert_button_theme, child_id(loc, identifier, 2), loc);
    if revert {
        picker_adopt_hsv(state, rgb_to_hsv(state.original_rgb_color));
        input_and_output_color_rgb.* = state.original_rgb_color;
    }

    state.dragging_in_ring_t = saturate(state.dragging_in_ring_t + state.cosmetic_dt * (ifx state.dragging_in_ring then 8.0 else -8.0));
    state.dragging_in_disc_t = saturate(state.dragging_in_disc_t + state.cosmetic_dt * (ifx state.dragging_in_disc then 8.0 else -8.0));
    still_dragging = state.dragging_in_disc || state.dragging_in_ring || state.dragging_in_h;

    return applied, still_dragging, state;
}

// Returns the height in pixels of the title bar of a subwindow with `theme`, or 0 if it has no title bar.
//
// The height is `theme.title_bar_size` times the render target height, which is `override_render_target_height`
// when that is above 0.
// Sources: [@valignatev/hitboxer, ui.jai:348]
get_title_bar_height :: (theme: *Subwindow_Theme, override_render_target_height: s32 = 0) -> float {
    h := render_height;
    if override_render_target_height > 0 h = override_render_target_height;
    if (theme.subwindow_flags & .TITLE_BAR) == 0 return 0;
    return theme.title_bar_size * cast(float) h;
}

// Returns the rectangle of a subwindow whose content area is `content_rect`, grown by the title bar height.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 2:47:31], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 2:47:31]
subwindow_rect_from_content_rect :: (content_rect: Rect, theme: *Subwindow_Theme, override_render_target_height: s32 = 0) -> Rect {
    r := content_rect;
    title := get_title_bar_height(theme, override_render_target_height);

    #if LEFT_HANDED r.y -= title;
    r.h += title;

    return r;
}

// Registers the subwindow described by `info` to be drawn this frame, and returns its state.
//
// The state is found from the call location `loc` and `identifier`, and takes a copy of `theme`. Nothing is
// drawn here: while `info.open` is true the state is added to the popups that [draw_subwindow] draws. A null
// `theme` selects the default theme. A subwindow with a higher `z` is drawn over those with a lower `z`; those with the same `z` are
// drawn in the order they were added or raised.
// Sources: [@valignatev/hitboxer, main.jai:1321], [@clorl/graph.jai, ui.jai:79], [@danieltan1517/chess-jai, ui.jai:460]
add_subwindow :: (info: *Subwindow_Info, theme: *Subwindow_Theme = null, identifier: s64 = 0, loc := #caller_location, z: s32 = 0) -> (state: *Subwindow_State) {
    if theme == null theme = *default_overall_theme.subwindow_theme;

    created: bool;
    state, created = find_or_create_state(Subwindow_State, get_hash(loc, identifier));
    state.hash = get_hash(loc, identifier);
    state.info = info;
    state.theme = theme.*;
    state.wants_draw = info.open;
    state.z = z;
    state.render_target_width = render_width;
    state.render_target_height = render_height;
    if info.open array_add_if_unique(*subwindow_popups, state);

    return state;
}

// Draws one open subwindow and handles its dragging, closing and resizing.
//
// Draws the background, the title bar (pressing it starts a drag), the close button when the theme has one,
// the content through `info.draw` clipped to the content rectangle, and the resize corner. Moving or
// resizing updates `info.rect`. Does nothing when `info` is null or closed.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 2:49:56], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 2:49:56], [@jblow-stream-2025-03-19-macrodata-refinement, 1:08:41]
draw_subwindow :: (state: *Subwindow_State) {
    if state.info == null || !state.info.open return;

    theme := *state.theme;
    full := state.info.rect;

    update_dragging(state, *full);
    state.info.rect = full;
    occluder_start(*state.widget, full);
    title, content := cut_top(full, get_title_bar_height(theme));

    state.title_bar_rect = title;
    state.content_rect = content;
    rounded_rectangle(full, theme.region_background.shape, theme.region_background.color, theme.region_background.frame_color);

    close_box: Rect;
    bar := title;

    // The close button has its own end of the title bar, so that the bar under it does not take its click.
    if (theme.subwindow_flags & .CLOSE_BUTTON) != 0 close_box, bar = cut_right(title, title.h * theme.close_button_width);

    if title.h > 0 {
        pressed := button(bar, state.info.title_text, *theme.title_bar, cast,no_check(s64) state.hash);
        if pressed {
            state.dragging = cast(type_of(state.dragging)) 1;
            state.dragging_last = mouse_position;
            active_widget_add(*state.widget, true);
        }
    }

    if (theme.subwindow_flags & .CLOSE_BUTTON) != 0 {
        pressed := button(close_box, "×", *theme.close_button, cast,no_check(s64) state.hash + 1);

        if pressed {
            state.info.open = false;
            active_widget_remove(*state.widget);
        }
    }

    if state.info.draw != null && state.info.open {
        push_scissor(content);
        state.info.draw(state, content, state.info.user_data);
        pop_scissor();
    }

    if (theme.subwindow_flags & .VISIBLE_RESIZE_CORNER) != 0 draw_resize_corner(theme, state, full);

    occluder_finish(*state.widget);
}

// Moves the subwindow to the end of the popup list, so that it is drawn last, on top of the others.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 0:52:10], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 2:50:14]
raise :: (state: *Subwindow_State) {
    state.wants_a_raise = true;
    state.info.wants_a_raise = true;
    array_ordered_remove_by_value(*subwindow_popups, state);
    array_add(*subwindow_popups, state);
}

// Applies the pointer's movement since the last call to `full` while the subwindow is being moved or
// resized.
//
// Ends the drag when the left button is up. A resize moves the edges chosen by `dragging_resize_control`,
// keeps the size at least `resize_minimum_size` times the render target, and derives the height from the
// width when `info.fixed_aspect_ratio` is above 0. With `.SNAP_EW` or `.SNAP_NS` chosen, a size within
// `resize_snap_margin` of `info.snap_to_size` becomes that size unless Shift is held.
// Sources: [@valignatev/hitboxer, ui.jai:383]
update_dragging :: (state: *Subwindow_State, full: *Rect) {
    if cast(u8) state.dragging == 0 return;

    if (ui_get_button_state(.MOUSE_BUTTON_LEFT) & .DOWN) == 0 {
        state.dragging = cast(type_of(state.dragging)) 0;
        active_widget_remove(*state.widget);
        return;
    }

    delta := mouse_position - state.dragging_last;

    state.dragging_last = mouse_position;
    if cast(u8) state.dragging == 1 {
        full.x += delta.x;
        full.y += delta.y;
    } else {
        flags := state.dragging_resize_control;
        if (flags & .EAST) != 0 full.w += delta.x;

        if (flags & .WEST) != 0 {
            full.x += delta.x;
            full.w -= delta.x;
        }

        #if LEFT_HANDED {
            if (flags & .SOUTH) != 0 full.h += delta.y;

            if (flags & .NORTH) != 0 {
                full.y += delta.y;
                full.h -= delta.y;
            }
        } else {
            if (flags & .NORTH) != 0 full.h += delta.y;

            if (flags & .SOUTH) != 0 {
                full.y += delta.y;
                full.h -= delta.y;
            }
        }

        if (ui_get_button_state(.SHIFT) & .DOWN) == 0 {
            margin := state.theme.resize_snap_margin * cast(float) render_height;
            snap := state.info.snap_to_size;

            if (flags & .SNAP_EW) != 0 && abs(full.w - snap.x) < margin {
                if (flags & .WEST) != 0 full.x += full.w - snap.x;
                full.w = snap.x;
            }

            if (flags & .SNAP_NS) != 0 && abs(full.h - snap.y) < margin {
                #if LEFT_HANDED {
                    if (flags & .NORTH) != 0 full.y += full.h - snap.y;
                } else {
                    if (flags & .SOUTH) != 0 full.y += full.h - snap.y;
                }

                full.h = snap.y;
            }
        }

        full.w = max(full.w, state.theme.resize_minimum_size.x * cast(float) render_width);
        full.h = max(full.h, state.theme.resize_minimum_size.y * cast(float) render_height);
        if state.info.fixed_aspect_ratio > 0 full.h = full.w / state.info.fixed_aspect_ratio;
    }
}

// Returns `flag` with `low` added when `mouse` is within `margin` of the start of the span from `x` of length
// `w`, or `high` when it is within `margin` of the end.
// Sources: [@valignatev/hitboxer, ui.jai:492]
maybe_diagonalize :: (flag: Resize_Controls, x: float, w: float, margin: float, low: Resize_Controls, high: Resize_Controls, mouse: float) -> Resize_Controls {
    if mouse < x + margin return flag | low;
    if mouse > x + w - margin return flag | high;
    return flag;
}

// Returns `f` with only the edges that `theme.resize_controls` allows.
// Sources: [@valignatev/hitboxer, ui.jai:546]
adjust_resize_control :: (theme: *Subwindow_Theme, state: *Subwindow_State, f: Resize_Controls) -> Resize_Controls {
    return f & theme.resize_controls;
}

// Starts a resize drag of the subwindow at the current pointer position.
//
// Resizes from the east and south edges when the state has no resize control yet.
// Sources: [@valignatev/hitboxer, ui.jai:545]
start_resizing :: (state: *Subwindow_State, f: Rect) {
    state.dragging = cast(type_of(state.dragging)) 2;
    state.dragging_start = mouse_position;
    state.dragging_last = mouse_position;
    if state.dragging_resize_control == 0 state.dragging_resize_control = .EAST | .SOUTH;

    active_widget_add(*state.widget, true);
}

// Returns the pointer image for dragging the edges in `flags`: diagonal for a corner, horizontal or
// vertical for an edge, and `.NORMAL` for none.
// Sources: [@valignatev/hitboxer, ui.jai:541]
get_pointer_from_resize_control :: (flags: Resize_Controls) -> Pointer_Image {
    if (flags & .EW) != 0 && (flags & .NS) != 0 {
        if (flags & .NE) == .NE || (flags & .SW) == .SW return .DRAGGING_NE_SW;
        return .DRAGGING_NW_SE;
    }

    if (flags & .EW) != 0 return .DRAGGING_HORIZONTAL;
    if (flags & .NS) != 0 return .DRAGGING_VERTICAL;

    return .NORMAL;
}

// Handles and draws the resize corner of the subwindow occupying `r`.
//
// A press on the corner square, whose side is `theme.resize_rect_size` times the shorter side of `r`,
// starts a resize from the east and south edges. A triangle is drawn there when the draw procedures
// provide one.
// Sources: [@valignatev/hitboxer, ui.jai:439]
draw_resize_corner :: (theme: *Subwindow_Theme, state: *Subwindow_State, r: Rect) {
    side := theme.resize_rect_size * min(r.w, r.h);
    corner := Rect.{ r.x + r.w - side, r.y, side, side };

    #if LEFT_HANDED corner.y = r.y + r.h - side;
    status := get_status_flags(corner, *state.widget);
    if (status & .PRESSED) != 0 {
        state.dragging_resize_control = .EAST | .SOUTH;
        start_resizing(state, r);
        click_consumed = true;
    }

    if draw_procs.immediate_triangle != null emit_triangle(.{ corner.x + corner.w, corner.y, 0 }, .{ corner.x + corner.w, corner.y + corner.h, 0 }, .{ corner.x, corner.y, 0 }, theme.resize_corner_color);
}
