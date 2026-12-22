// The viewport pane: the game seen by the editor's camera, drawn by the engine's renderer into a
// texture that a `gpu_view` pane shows, with the editor's overlays on top: the transform gizmo, the
// view-orientation widget, the marquee and floating toolbars.
//
// Pointer controls:
// - left click selects (shift or ctrl adds), left drag on empty space draws a marquee, left drag on
//   the gizmo moves, turns or scales the selection (ctrl flips snapping);
// - right drag looks around, and WASD, Q and E fly while it is held (shift is faster); a right
//   click opens the menu for what is under the pointer;
// - alt and left drag orbit around the pivot, middle drag pans, the wheel zooms toward the pivot;
// - clicking an axis of the orientation widget looks along it, its label switches perspective.
//
// While the game plays, all of it goes to the game instead and the overlays are hidden (see `play.jai`).

// Makes the renderer on the UI's GPU device. The texture it draws into is made when the pane first
// reports its size.
create_viewport_renderer :: (ed: *Editor) {
    // Borrowed: closing the renderer releases nothing of the UI's device.
    device := borrow_device(ed.gpu.instance, ed.gpu.adapter, ed.gpu.device, ed.gpu.queue);

    ed.renderer = create_renderer(*device, .RGBA8Unorm, ed.render_settings);
    ed.owns_renderer = true;
}

// Releases the renderer and the render targets.
destroy_viewport_renderer :: (ed: *Editor) {
    if ed.viewport_view set(ed.viewport_view, cast(WGPUTextureView) null);

    if ed.renderer {
        // Their callbacks write to `viewport_frames`.
        webgpu_frames_drain(*ed.viewport_frames, ed.renderer.gpu.instance);
        release(*ed.viewport_target);
        release(*ed.retired_target);
        destroy_renderer(ed.renderer);
        ed.renderer = null;
    }
}

// The pane's size in pixels changed: the next render makes a texture of that size.
viewport_resized :: (ed: *Editor, width: int, height: int) {
    ed.viewport.width = max(width, 1);
    ed.viewport.height = max(height, 1);
}

// Where the game's screen-space sprites and text start in the viewport, in pixels of its texture:
// just below the toolbar, as far under it as the toolbar is from the top, as of the last layout.
// The corner while the toolbar has not been laid out.
viewport_ui_origin :: (ed: *Editor) -> Vec2 {
    if !ed.viewport_node || !ed.viewport_toolbar return .{};

    view := ed.viewport_node.rect;
    bar := ed.viewport_toolbar.rect;

    if bar.h <= 0 return .{};

    return .{ 0, (bar.y + bar.h - view.y + (bar.y - view.y)) * viewport_scale(ed) };
}

// How wide the game's screen-space part of the viewport is, from `viewport_ui_origin`, in pixels of
// its texture: up to the orientation widget, with the same gap the widget keeps from the edge. Zero
// (the whole width) while the toolbar has not been laid out.
viewport_ui_width :: (ed: *Editor) -> float {
    if !ed.viewport_node || !ed.viewport_toolbar || ed.viewport_toolbar.rect.h <= 0 return 0;

    center, radius := view_widget_frame(ed);
    return max(center.x - radius - 10 * viewport_scale(ed) - viewport_ui_origin(ed).x, 1);
}

// Moves the camera for the frame: a glide in progress, or flying with the keys held. WASD moves,
// Q and E go down and up, shift is fast.
viewport_update :: (ed: *Editor, dt: float) {
    viewport := *ed.viewport;

    ed.game.view_size = .{ cast(float) viewport.width, cast(float) viewport.height };
    ed.game.input.has_focus = game_has_keyboard(ed);
    camera_tick(*ed.camera, dt);

    // Read the keys while the camera is being flown; tests set `viewport.move` themselves.
    if viewport.flying && ed.ui {
        down :: (key: u8) -> bool {
            return input_button_states[cast(int) key] & .DOWN != .NONE;
        };

        viewport.move = .{
            (ifx down(#char "D") then 1.0 else 0.0) - (ifx down(#char "A") then 1.0 else 0.0),
            (ifx down(#char "E") then 1.0 else 0.0) - (ifx down(#char "Q") then 1.0 else 0.0),
            (ifx down(#char "W") then 1.0 else 0.0) - (ifx down(#char "S") then 1.0 else 0.0),
        };
        viewport.fast = input_button_states[cast(int) Key_Code.SHIFT] & .DOWN != .NONE;
    }

    if viewport.flying && (viewport.move.x != 0 || viewport.move.y != 0 || viewport.move.z != 0) {
        fly_move(*ed.camera, viewport.move, dt, viewport.fast);
    }
}

// How long after the last input the viewport's light is refined again.
REFINE_AFTER_SECONDS :: 0.5;

// Draws the game into the viewport texture (making or resizing it first) and tells the pane.
render_viewport :: (ed: *Editor) {
    if !ed.renderer return;

    // With as many frames as may be still on the GPU, this one is left for a later tick: queued
    // behind them it would only make input wait longer.
    webgpu_frames_update(*ed.viewport_frames, ed.renderer.gpu.instance);
    if !webgpu_frames_have_room(*ed.viewport_frames) return;

    // The previous frame's old target is safe to free now.
    release(*ed.retired_target);

    width := cast(s32) ed.viewport.width;
    height := cast(s32) ed.viewport.height;

    if width != ed.viewport_target.width || height != ed.viewport_target.height {
        ed.retired_target = ed.viewport_target;
        ed.viewport_target = create_texture(*ed.renderer.gpu, width, height, .RGBA8Unorm, .RenderAttachment | .TextureBinding | .CopySrc, label = "editor viewport");

        if ed.viewport_view set(ed.viewport_view, ed.viewport_target.view);
    }

    ed.renderer.settings = ed.render_settings;
    // Tracing probes takes long enough on a slow GPU to hold up the answer to input.
    ed.renderer.refine = !ed.ui || !ed.ui.last_input_time || ed.ui.now - ed.ui.last_input_time >= REFINE_AFTER_SECONDS;
    drawn := ed.renderer.stats.frames;

    view := viewport_view(ed);
    view.ui_origin = viewport_ui_origin(ed);
    view.ui_width = viewport_ui_width(ed);
    render_view(ed.renderer, ed.game, ed.viewport_target, view);

    if ed.renderer.stats.frames != drawn webgpu_frame_submitted(*ed.viewport_frames, ed.renderer.gpu.queue);

    // A reused frame left the texture as it was: the window has nothing new to show.
    if ed.viewport_node && ed.renderer.stats.frames != drawn refresh_gpu_view(ed.viewport_node);
}

// Frames the selection (or the whole scene when nothing is selected).
frame_selection :: (ed: *Editor, instant := false) {
    world := *ed.game.world;
    lo := Vec3.{ FLOAT_MAX, FLOAT_MAX, FLOAT_MAX };
    hi := -lo;
    any := false;

    grow :: (e: Entity) #expand {
        if !alive(world, e) || !has(world, e, World_Matrix) return;

        placed := get(world, e, World_Matrix).transform;
        bounds := pick_bounds(ed.game, e);
        c := center(bounds);
        x := half_extents(bounds);

        for corner: 0..7 {
            local := Vec3.{
                c.x + ifx corner & 1 then x.x else -x.x,
                c.y + ifx corner & 2 then x.y else -x.y,
                c.z + ifx corner & 4 then x.z else -x.z,
            };
            p := transform_point(placed, local);

            lo = .{ min(lo.x, p.x), min(lo.y, p.y), min(lo.z, p.z) };
            hi = .{ max(hi.x, p.x), max(hi.y, p.y), max(hi.z, p.z) };
            any = true;
        }
    }

    if ed.selection.count {
        for ed.selection grow(it);
    } else {
        for view: query(world, .[World_Matrix], .[Editor_Only]) for entities(view) grow(it);
    }

    if !any return;

    focus_camera(*ed.camera, (lo + hi) * 0.5, length(hi - lo) * 0.5, instant);
}

// Whether a key plays, stops or pauses the game: the shortcuts that stay the editor's while it plays.
is_play_shortcut :: (key: Key_Code, mods: Modifiers) -> bool {
    return primary_held(mods) && !mods.alt && cast(u32) key == #char "P";
}

// Keyboard shortcuts of the viewport: Q, W, E, R pick the tool, X toggles world and local, F frames,
// Delete deletes, Ctrl+D duplicates, Ctrl+A selects all, Ctrl+Z and Ctrl+Shift+Z undo and redo,
// Escape cancels a drag or clears the selection.
editor_shortcut :: (ed: *Editor, key: Key_Code, mods: Modifiers) -> bool {
    primary := primary_held(mods);
    letter := cast(u32) key;

    if primary && mods.shift && letter == #char "K" {
        open_palette(ed);
        return true;
    }

    command := shortcut_command(ed, key, mods);

    if command {
        run_plugin_command(ed, command);
        return true;
    }

    if primary {
        if letter == #char "Z" {
            if mods.shift redo(ed);
            else undo(ed);
            return true;
        }

        if letter == #char "Y" {
            redo(ed);
            return true;
        }

        if letter == #char "D" {
            duplicate_selection(ed);
            return true;
        }

        if letter == #char "A" {
            select_all(ed);
            return true;
        }

        if letter == #char "S" {
            if mods.shift ask_path(ed, .SAVE_SCENE);
            else save_scene_clicked(ed);
            return true;
        }

        if letter == #char "O" {
            ask_path(ed, .OPEN_SCENE);
            return true;
        }

        if letter == #char "N" {
            ask_new_scene(ed);
            return true;
        }

        if letter == #char "P" {
            if mods.shift editor_pause(ed);
            else toggle_play(ed);
            return true;
        }

        if letter == #char "R" {
            start_script_build(ed);
            return true;
        }

        return false;
    }

    if key == .ESCAPE {
        if ed.plugins.pressed end_tool_stroke(ed);
        else if ed.plugins.active_tool deactivate_tool(ed);
        else if ed.gizmo.active != .NONE gizmo_cancel(ed);
        else clear_selection(ed);

        return true;
    }

    if key == .DELETE {
        delete_selection(ed);
        return true;
    }

    if key == .F2 {
        begin_rename(ed, ed.primary);
        return true;
    }

    if key == .F1 {
        show_shortcuts(ed);
        return true;
    }

    if letter == #char "Q" {
        deactivate_tool(ed);
        ed.gizmo.visible = false;
        return true;
    }

    if letter == #char "W" {
        deactivate_tool(ed);
        ed.gizmo.mode = .TRANSLATE;
        ed.gizmo.visible = true;
        return true;
    }

    if letter == #char "E" {
        deactivate_tool(ed);
        ed.gizmo.mode = .ROTATE;
        ed.gizmo.visible = true;
        return true;
    }

    if letter == #char "R" {
        deactivate_tool(ed);
        ed.gizmo.mode = .SCALE;
        ed.gizmo.visible = true;
        return true;
    }

    if letter == #char "X" {
        ed.gizmo.space = ifx ed.gizmo.space == .WORLD then .LOCAL else .WORLD;
        return true;
    }

    if letter == #char "F" {
        frame_selection(ed);
        return true;
    }

    return false;
}

// Selects every entity the editor shows.
select_all :: (ed: *Editor) {
    clear_selection(ed);
    for view: query(*ed.game.world, .[Transform], .[Editor_Only]) for entities(view) select_add(ed, it);
}

// Selects the entities whose origin is inside a rectangle of the viewport (in pixels). `additive`
// keeps what was selected before.
marquee_select :: (ed: *Editor, x0: float, y0: float, x1: float, y1: float, additive: bool) {
    left := min(x0, x1);
    right := max(x0, x1);
    top := min(y0, y1);
    bottom := max(y0, y1);

    if !additive clear_selection(ed);

    world := *ed.game.world;

    for view: query(world, .[Transform, World_Matrix], .[Editor_Only]) {
        list := entities(view);
        matrices := column(view, World_Matrix);

        for matrices {
            pixel, visible := world_to_pixel(ed.camera, ed.viewport.width, ed.viewport.height, it.transform.position);
            if visible && pixel.x >= left && pixel.x <= right && pixel.y >= top && pixel.y <= bottom select_add(ed, list[it_index]);
        }
    }
}

// --- The orientation widget ---

// The orientation widget's centre and radius in viewport pixels.
view_widget_frame :: (ed: *Editor) -> Vec2, float {
    k := viewport_scale(ed);
    radius := 32 * k;
    // Right-aligned with the toolbars, just under them.
    return .{ cast(float) ed.viewport.width - radius - 10 * k, radius + 58 * k }, radius;
}

// One of the six axis ends of the orientation widget: where it is in pixels and how near the viewer.
View_Widget_End :: struct {
    direction: View_Direction;
    position: Vec2;
    depth: float; // larger is nearer the viewer
    positive: bool;
    axis: int;
}

// The axis ends of the orientation widget, far ones first.
view_widget_ends :: (ed: *Editor) -> [6] View_Widget_End {
    center, radius := view_widget_frame(ed);
    inverse := conjugate(camera_rotation(ed.camera));
    ends: [6] View_Widget_End;

    directions := View_Direction.[.RIGHT, .LEFT, .TOP, .BOTTOM, .FRONT, .BACK];

    for i: 0..5 {
        axis := i / 2;
        sign := ifx i % 2 == 0 then 1.0 else -1.0;
        v := inverse * (axis_of(.{ 0, 0, 0, 1 }, axis) * sign);
        ends[i] = .{ directions[i], center + Vec2.{ v.x, -v.y } * (radius * 0.78), v.z, sign > 0, axis };
    }

    // Far ends first, so near ones draw over them and win hit tests.
    for i: 1..5 {
        j := i;
        while j > 0 && ends[j - 1].depth > ends[j].depth {
            ends[j - 1], ends[j] = ends[j], ends[j - 1];
            j -= 1;
        }
    }

    return ends;
}

// The middle of the orientation widget's "Persp" or "Iso" label, in viewport pixels.
view_widget_label :: (ed: *Editor) -> Vec2 {
    center, radius := view_widget_frame(ed);
    return center + Vec2.{ 0, radius + 14 * viewport_scale(ed) };
}

// What the pointer is over on the orientation widget: an axis end by index, the label (-1), or
// nothing (false).
view_widget_hit :: (ed: *Editor, px: float, py: float) -> hit: bool, end: int {
    center, radius := view_widget_frame(ed);
    p := Vec2.{ px, py };
    k := viewport_scale(ed);

    label := view_widget_label(ed);

    if abs(p.x - label.x) <= 22 * k && abs(p.y - label.y) <= 9 * k return true, -1;

    if length(p - center) > radius * 1.15 return false, 0;

    ends := view_widget_ends(ed);
    for < ends if length(p - it.position) <= 9 * k return true, it_index;

    return false, 0;
}

// Acts on a click of the orientation widget.
view_widget_click :: (ed: *Editor, end: int) {
    if end < 0 {
        toggle_orthographic(*ed.camera);
        return;
    }

    ends := view_widget_ends(ed);

    snap_view(*ed.camera, ends[end].direction);
}

// --- Input ---

// How many notches a wheel event turned, positive away from the user.
wheel_notches :: (event: Gpu_View_Event) -> float {
    return -event.dy / 40;
}

// Ends what a held button does in the viewport: flying, panning, a drag of the gizmo or of a tool.
release_viewport_pointer :: (ed: *Editor) {
    viewport := *ed.viewport;

    end_tool_stroke(ed);
    if viewport.dragging_gizmo gizmo_end(ed);

    viewport.dragging_gizmo = false;
    viewport.flying = false;
    viewport.orbiting = false;
    viewport.panning = false;
    viewport.left_down = false;
    viewport.marquee = false;
    viewport.move = .{};
}

// What the viewport does with a pointer or key event (see `Gpu_View_Event`).
viewport_input :: (ed: *Editor, event: Gpu_View_Event) {
    viewport := *ed.viewport;

    if ed.game.state == .PLAYING {
        game_input(ed, event);
        return;
    }

    if event.kind == {
        case .DOWN;
            viewport.pointer_x = event.x;
            viewport.pointer_y = event.y;

            if event.button == .RIGHT && event.mods.shift {
                // Shift and the right button: send the selected agents to the point on the mesh.
                ray := camera_pixel_ray(ed.camera, viewport.width, viewport.height, event.x, event.y);
                point, hit := raycast_navmesh(ed.game, ray.origin, ray.direction);
                if hit send_selection_to(ed, point);
            } else if event.button == .RIGHT {
                viewport.flying = true;
                viewport.right_travel = 0;
            } else if event.button == .MIDDLE {
                viewport.panning = true;
            } else if event.button == .LEFT {
                hit, end := view_widget_hit(ed, event.x, event.y);

                if event.mods.alt {
                    viewport.orbiting = true;
                } else if hit {
                    view_widget_click(ed, end);
                } else if tool_event(ed, .DOWN, event.x, event.y, event.mods) {
                    // a plugin's tool has the button until it comes up
                } else if gizmo_begin(ed, event.x, event.y, event.mods.ctrl) {
                    viewport.dragging_gizmo = true;
                } else {
                    viewport.left_down = true;
                    viewport.down_x = event.x;
                    viewport.down_y = event.y;
                }
            }

        case .MOVE;
            viewport.pointer_x = event.x;
            viewport.pointer_y = event.y;

            if viewport.flying {
                fly_look(*ed.camera, event.dx, event.dy);
                viewport.right_travel += abs(event.dx) + abs(event.dy);
            } else if viewport.orbiting orbit(*ed.camera, event.dx, event.dy);
            else if viewport.panning pan(*ed.camera, event.dx, event.dy, viewport.height);
            else if ed.plugins.pressed tool_event(ed, .MOVE, event.x, event.y, event.mods);
            else if viewport.dragging_gizmo gizmo_update(ed, event.x, event.y);
            else if viewport.left_down {
                if abs(event.x - viewport.down_x) > 4 || abs(event.y - viewport.down_y) > 4 viewport.marquee = true;
            } else if ed.plugins.active_tool {
                tool_event(ed, .MOVE, event.x, event.y, event.mods);
            } else {
                ed.gizmo.hot = gizmo_hit_test(ed, event.x, event.y);
                hit, end := view_widget_hit(ed, event.x, event.y);
                viewport.view_hot = ifx hit then end else -2;
            }

        case .UP;
            if event.button == .RIGHT {
                // A right click that did not look around opens the menu for what is under it.
                if viewport.flying && viewport.right_travel <= 4 viewport_context_menu(ed, event.x, event.y);
                viewport.flying = false;
                viewport.move = .{};
            } else if event.button == .MIDDLE {
                viewport.panning = false;
            } else if event.button == .LEFT {
                additive := event.mods.shift || event.mods.ctrl;

                if viewport.orbiting {
                    viewport.orbiting = false;
                } else if ed.plugins.pressed {
                    tool_event(ed, .UP, event.x, event.y, event.mods);
                } else if viewport.dragging_gizmo {
                    gizmo_end(ed);
                    viewport.dragging_gizmo = false;
                } else if viewport.marquee {
                    marquee_select(ed, viewport.down_x, viewport.down_y, event.x, event.y, additive);
                } else if viewport.left_down {
                    click_select(ed, event.x, event.y, additive);
                }

                viewport.left_down = false;
                viewport.marquee = false;
            }

        case .WHEEL;
            dolly(*ed.camera, wheel_notches(event));

        case .KEY;
            editor_shortcut(ed, event.key, event.mods);

        case .FOCUS_LOST;
            end_tool_stroke(ed);
            viewport.flying = false;
            viewport.orbiting = false;
            viewport.panning = false;
            viewport.move = .{};

        case .KEY_UP; #through;
        case .TEXT; // typed text is for text fields, not the viewport
    }
}

// --- Drawing the overlays ---

// Paints the overlays over the viewport: the gizmo, the marquee, the drag readout and the
// orientation widget. Shapes are built in viewport pixels and drawn in points.
viewport_overlay_paint :: (ui: *UI_State, node: *Node) {
    ed := cast(*Editor) node.paint_data;

    get(ed.overlay_signal); // redrawn when what it draws changes (`overlay_key`)
    if ed.game.state == .PLAYING return;

    r := node.rect;
    k := viewport_scale(ed);

    to_points :: (p: Vec2) -> Vec2 #expand {
        return .{ r.x + p.x / k, r.y + p.y / k };
    }

    push_clip(ui, r);
    defer pop_clip(ui);

    // The gizmo.
    build_gizmo_shapes(ed);

    for *shape: ed.gizmo.shapes {
        points: [GIZMO_MAX_POINTS] Vec2;
        for i: 0..shape.count - 1 points[i] = to_points(shape.points[i]);

        view := array_view(points, 0, shape.count);

        if shape.kind == {
            case .STROKE; draw_polyline(ui, view, shape.width / k, shape.color);
            case .FILL; draw_polygon(ui, view, shape.color);
            case .DISC; draw_circle(ui, view[0], shape.radius / k, shape.color);
            case .RING; draw_circle_outline(ui, view[0], shape.radius / k, shape.width / k, shape.color);
        }
    }

    // The active plugin tool's drawing.
    build_tool_shapes(ed);

    for *shape: ed.plugins.shapes {
        points: [GIZMO_MAX_POINTS] Vec2;
        for i: 0..shape.count - 1 points[i] = to_points(shape.points[i]);

        view := array_view(points, 0, shape.count);

        if shape.kind == {
            case .STROKE; draw_polyline(ui, view, shape.width / k, shape.color);
            case .FILL; draw_polygon(ui, view, shape.color);
            case .DISC; draw_circle(ui, view[0], shape.radius / k, shape.color);
            case .RING; draw_circle_outline(ui, view[0], shape.radius / k, shape.width / k, shape.color);
        }
    }

    for ed.plugins.texts {
        at := to_points(it.position);
        draw_text(ui, at.x, at.y, it.text, .{ size = 12, color = it.color });
    }

    t := theme();
    viewport := *ed.viewport;

    // The marquee.
    if viewport.marquee {
        a := to_points(.{ viewport.down_x, viewport.down_y });
        b := to_points(.{ viewport.pointer_x, viewport.pointer_y });
        box := UI_Rect.{ min(a.x, b.x), min(a.y, b.y), abs(a.x - b.x), abs(a.y - b.y) };
        draw_rect(ui, box, with_alpha(t.accent, 0.14), 0, 1, with_alpha(t.accent, 0.8));
    }

    // What the drag did so far, beside the pointer.
    readout := gizmo_readout(ed);
    if readout.count {
        style := Text_Style.{ size = 12, color = .{ 1, 1, 1, 1 } };
        width := text_width(*ui.text, readout, style);
        p := to_points(.{ viewport.pointer_x, viewport.pointer_y }) + Vec2.{ 16, 14 };

        draw_rect(ui, .{ p.x - 6, p.y - 3, width + 12, 20 }, .{ 0.08, 0.09, 0.11, 0.85 }, 4);
        draw_text(ui, p.x, p.y, readout, style);
    }

    // The orientation widget.
    center, radius := view_widget_frame(ed);
    c := to_points(center);

    draw_shadow(ui, .{ c.x - radius / k, c.y - radius / k, radius / k * 2, radius / k * 2 }, radius / k, 14, with_alpha(theme().shadow, 0.25), 0, 3);
    draw_circle(ui, c, radius / k, with_alpha(rgb(23, 23, 23), ifx viewport.view_hot != -2 then 0.6 else 0.4));

    for end: view_widget_ends(ed) {
        p := to_points(end.position);
        color := GIZMO_AXIS_COLORS[end.axis];
        hot := viewport.view_hot == it_index;

        if hot color = GIZMO_HOT;

        if end.positive {
            draw_line(ui, c, p, 2, color);
            draw_circle(ui, p, 8, color);
            letter := string.["X", "Y", "Z"][end.axis];
            style := Text_Style.{ size = 10, color = .{ 0.06, 0.07, 0.08, 1 } };

            draw_text(ui, p.x - text_width(*ui.text, letter, style) / 2, p.y - 6.5, letter, style);
        } else {
            draw_circle(ui, p, 6.5, with_alpha(color, ifx hot then 0.9 else 0.35));
            draw_circle_outline(ui, p, 6.5, 1.5, color);
        }
    }

    // The projection's name in a small pill, so it reads over a bright sky as well as a dark one.
    name := ifx ed.camera.orthographic then "Iso" else "Persp";
    style := Text_Style.{ font = .SANS, size = 11, color = ifx viewport.view_hot == -1 then GIZMO_HOT else with_alpha(rgb(235, 235, 235), 0.95) };
    label := to_points(view_widget_label(ed));
    metrics := font_metrics(*ui.text, style.font, style.size);
    width := text_width(*ui.text, name, style);
    pill := UI_Rect.{ label.x - width / 2 - 8, label.y - 9, width + 16, 18 };

    draw_rect(ui, pill, with_alpha(rgb(23, 23, 23), ifx viewport.view_hot == -1 then 0.75 else 0.55), 9);
    draw_text(ui, label.x - width / 2, label.y - metrics.line_height / 2, name, style);
}

// A hash of everything `viewport_overlay_paint` draws, so it paints again only when that changes.
overlay_key :: (ed: *Editor) -> u64 {
    h: u64 = HASH_SEED;

    fold :: (value: $T) #expand {
        h = hash_bytes(h, *value, size_of(T));
    }

    fold(ed.game.state == .PLAYING);
    build_gizmo_shapes(ed);

    for ed.gizmo.shapes {
        fold(it.kind);
        fold(it.color);
        fold(it.width);
        fold(it.radius);
        h = hash_bytes(h, it.points.data, cast(u64) (it.count * size_of(Vec2)));
    }

    build_tool_shapes(ed);

    for ed.plugins.shapes {
        fold(it.kind);
        fold(it.color);
        fold(it.width);
        h = hash_bytes(h, it.points.data, cast(u64) (it.count * size_of(Vec2)));
    }

    for ed.plugins.texts {
        fold(it.position);
        fold(it.color);
        h = hash_bytes(h, it.text.data, cast(u64) it.text.count);
    }

    viewport := *ed.viewport;
    readout := gizmo_readout(ed);

    h = hash_bytes(h, readout.data, cast(u64) readout.count);
    fold(viewport.marquee);

    if viewport.marquee || readout.count {
        fold(Vec4.{ viewport.down_x, viewport.down_y, viewport.pointer_x, viewport.pointer_y });
    }

    ends := view_widget_ends(ed);

    fold(ends);
    fold(viewport.view_hot);
    fold(ed.camera.orthographic);
    fold(viewport_scale(ed));
    fold(Vec2.{ cast(float) viewport.width, cast(float) viewport.height });

    return h;
}

// A key of the settings the viewport's tool buttons show; their `is_on` reads only these.
tool_state_key :: (ed: *Editor) -> u64 {
    g := *ed.gizmo;
    bits := cast(u64) g.mode;
    bits = bits * 8 + cast(u64) g.space;
    bits = bits * 8 + cast(u64) g.pivot_mode;
    bits = bits * 2 + cast(u64) g.visible;
    bits = bits * 2 + cast(u64) g.snap;
    bits = bits * 2 + cast(u64) ed.show_grid;
    bits = bits * 2 + cast(u64) ed.show_scene_gizmos;
    bits = bits * 64 + cast(u64) ed.plugins.epoch % 64;

    for ed.plugins.tools if ed.plugins.active_tool == it bits = bits * 64 + cast(u64) it_index + 1;

    return bits;
}

// --- Floating toolbars ---

// A small button over the viewport that shows whether its setting is on.
Tool_Button :: struct {
    ed: *Editor;
    icon: Icon;
    icon_off: Icon; // shown while `is_on` says no, when set (a two-state toggle)
    is_on: (ed: *Editor) -> bool;
    act: (ed: *Editor);
    tool: *Plugin_Tool; // a plugin's tool: the button shows whether it is the active one and toggles it
}

tool_button_paint :: (ui: *UI_State, node: *Node) {
    b := cast(*Tool_Button) node.paint_data;

    get(b.ed.tools_signal);
    t := theme();

    on := ifx b.tool then b.ed.plugins.active_tool == b.tool else b.is_on && b.is_on(b.ed);
    interaction := interaction_of(node);
    r := node.rect;

    if on {
        draw_rect(ui, r, with_alpha(t.text, 0.16), 5);
    } else if interaction.hover_t > 0 {
        draw_rect(ui, r, with_alpha(t.text, 0.1 * interaction.hover_t), 5);
    }

    kind := b.icon;
    if !on && b.icon_off != .NONE kind = b.icon_off;

    color := ifx on then t.text else with_alpha(t.text_muted, t.text_muted.a + (1 - t.text_muted.a) * interaction.hover_t);

    draw_icon(ui, kind, .{ r.x + (r.w - 16) / 2, r.y + (r.h - 16) / 2, 16, 16 }, color);
}

// An icon button for the viewport's toolbars, named `text` (its tooltip and label). `is_on` (may
// be null) says whether to show it pressed, from settings `tool_state_key` covers; with `icon_off`
// it shows that icon while off instead.
tool_button :: (ed: *Editor, icon: Icon, text: string, is_on: (ed: *Editor) -> bool, act: (ed: *Editor), icon_off := Icon.NONE) -> *Node {
    b := scoped_new(Tool_Button);
    b.ed = ed;
    b.icon = icon;
    b.icon_off = icon_off;
    b.is_on = is_on;
    b.act = act;

    node := widget(.LEAF, .CUSTOM, .{ width = 28, height = 26 });
    node.pointer = true;
    node.animated = true;
    node.paint = tool_button_paint;
    node.paint_data = b;
    node.on_click = handler(b, (b: *Tool_Button) {
        b.act(b.ed);
    });
    set_label(node, text);
    tooltip(node, text);

    return node;
}

// A button that makes a plugin's tool the active one, or gives the left button back when it is.
plugin_tool_button :: (ed: *Editor, tool: *Plugin_Tool) -> *Node {
    b := scoped_new(Tool_Button);
    b.ed = ed;
    b.icon = .RECT_TOOL;
    b.tool = tool;

    node := widget(.LEAF, .CUSTOM, .{ width = 28, height = 26 });
    node.pointer = true;
    node.animated = true;
    node.paint = tool_button_paint;
    node.paint_data = b;
    node.on_click = handler(b, (b: *Tool_Button) {
        toggle_tool(b.tool);
    });
    set_label(node, tool.label);
    tooltip(node, tool.label);

    return node;
}

// A floating group of tool buttons: a translucent pill with a soft shadow.
tool_group :: () -> Widget_Container {
    t := theme();

    return row(.{
        gap = 2,
        padding = 3,
        align = .CENTER,
        radius = 8,
        background = with_alpha(t.surface_overlay, 0.82),
        highlight = with_alpha(t.highlight, 0.6),
        shadow = .{ color = with_alpha(t.shadow, 0.35), blur = 16, offset_y = 4 },
    });
}

// The bar of tools and toggles at the top of the viewport.
build_viewport_toolbars :: (ed: *Editor) {
    on_cleanup(ed, (ed: *Editor) {
        ed.viewport_toolbar = null;
    });

    for column(.{ grow = 1, padding = 8 }) {
        bar := row(.{ gap = 8, align = .CENTER });

        ed.viewport_toolbar = bar.node;

        for bar {
            for tool_group() {
                tool_button(ed, .SELECT, "Select (Q)", (ed: *Editor) -> bool {
                    return !ed.gizmo.visible && !ed.plugins.active_tool;
                }, (ed: *Editor) {
                    deactivate_tool(ed);
                    ed.gizmo.visible = false;
                });
                tool_button(ed, .MOVE, "Move (W)", (ed: *Editor) -> bool {
                    return ed.gizmo.visible && ed.gizmo.mode == .TRANSLATE && !ed.plugins.active_tool;
                }, (ed: *Editor) {
                    deactivate_tool(ed);
                    ed.gizmo.visible = true;
                    ed.gizmo.mode = .TRANSLATE;
                });
                tool_button(ed, .ROTATE, "Rotate (E)", (ed: *Editor) -> bool {
                    return ed.gizmo.visible && ed.gizmo.mode == .ROTATE && !ed.plugins.active_tool;
                }, (ed: *Editor) {
                    deactivate_tool(ed);
                    ed.gizmo.visible = true;
                    ed.gizmo.mode = .ROTATE;
                });
                tool_button(ed, .SCALE, "Scale (R)", (ed: *Editor) -> bool {
                    return ed.gizmo.visible && ed.gizmo.mode == .SCALE && !ed.plugins.active_tool;
                }, (ed: *Editor) {
                    deactivate_tool(ed);
                    ed.gizmo.visible = true;
                    ed.gizmo.mode = .SCALE;
                });
            }

            each(ed, (ed: *Editor) -> int {
                get(ed.structure_signal);
                return ifx ed.plugins.tools.count then 1 else 0;
            }, (ed: *Editor, index: int) -> u64 {
                return cast(u64) ed.plugins.epoch;
            }, (ed: *Editor, item: *Each_Item) {
                for tool_group() {
                    for ed.plugins.tools plugin_tool_button(ed, it);
                }
            });

            for tool_group() {
                tool_button(ed, .LOCAL, "Local / world space (X)", (ed: *Editor) -> bool {
                    return ed.gizmo.space == .LOCAL;
                }, (ed: *Editor) {
                    ed.gizmo.space = ifx ed.gizmo.space == .WORLD then .LOCAL else .WORLD;
                }, icon_off = .GLOBE);
                tool_button(ed, .CUBE, "Pivot / selection centre", (ed: *Editor) -> bool {
                    return ed.gizmo.pivot_mode == .CENTER;
                }, (ed: *Editor) {
                    ed.gizmo.pivot_mode = ifx ed.gizmo.pivot_mode == .PIVOT then .CENTER else .PIVOT;
                }, icon_off = .PIN);
                tool_button(ed, .MAGNET, "Snap (hold Ctrl to flip)", (ed: *Editor) -> bool {
                    return ed.gizmo.snap;
                }, (ed: *Editor) {
                    ed.gizmo.snap = !ed.gizmo.snap;
                });
            }

            spacer();

            for tool_group() {
                tool_button(ed, .GRID, "Grid", (ed: *Editor) -> bool {
                    return ed.show_grid;
                }, (ed: *Editor) {
                    ed.show_grid = !ed.show_grid;
                });
                tool_button(ed, .EYE, "Scene gizmos", (ed: *Editor) -> bool {
                    return ed.show_scene_gizmos;
                }, (ed: *Editor) {
                    ed.show_scene_gizmos = !ed.show_scene_gizmos;
                }, icon_off = .EYE_OFF);
                tool_button(ed, .SEARCH, "Frame selected (F)", null, (ed: *Editor) {
                    frame_selection(ed);
                });
            }
        }
    }
}

// Builds the viewport pane: the rendered view, the painted overlays and the toolbars over it.
build_viewport_pane :: (ed: *Editor) {
    on_cleanup(ed, (ed: *Editor) {
        ed.viewport_node = null;
        ed.viewport_overlay = null;
    });

    for stack(.{ grow = 1 }) {
        ed.viewport_node = gpu_view(ed.viewport_view, .{
            on_resize = gpu_resize_handler(ed, viewport_resized),
            on_input = gpu_input_handler(ed, viewport_input),
        });

        overlay := widget(.LEAF, .CUSTOM, .{ grow = 1 });
        overlay.paint = viewport_overlay_paint;
        overlay.paint_data = ed;
        ed.viewport_overlay = overlay;

        show(ed, (ed: *Editor) -> bool {
            get(ed.structure_signal);
            return ed.game.state != .PLAYING;
        }, build_viewport_toolbars);
    }

    if ed.viewport.focus_when_built {
        ed.viewport.focus_when_built = false;
        focus_node(ed.viewport_node.ui, ed.viewport_node);
    }
}

// The entity menu for what is under a right click, or the create menu over empty space.
viewport_context_menu :: (ed: *Editor, px: float, py: float) {
    ray := camera_pixel_ray(ed.camera, ed.viewport.width, ed.viewport.height, px, py);
    hit := pick_entity(ed.game, ray);

    if is_valid(hit) {
        if !is_selected(ed, hit) select_only(ed, hit);
        open_entity_menu(ed, hit);
    } else {
        open_create_menu(ed, NO_ENTITY, .{}, at_pointer = true);
    }
}
