// The animation timeline pane: tracks of keyframe curves for properties of the selected entity,
// a ruler with a playhead you scrub, keys you drag, and play, add key and delete key buttons. The
// model is `timeline.jai`; this file draws it and turns pointer input into calls on it.

TIMELINE_RULER :: 22.0;
TIMELINE_LANE :: 56.0;

// Where on the canvas a time and a value are.
Timeline_View :: struct {
    ed: *Editor;
    node: *Node;
    scrubbing: bool;
    dragging_key: bool;
    tick: *Signal(int); // bumped to repaint after input
}

// Pixels per second of the canvas.
timeline_scale :: (view: *Timeline_View) -> float {
    return max(view.node.rect.w, 1) / max(view.ed.timeline.view_duration, 0.1);
}

// The value range a lane shows for a track (its curve's bounds, with some room).
lane_range :: (curve: *Curve) -> low: float, high: float {
    bounds := curve_bounds(curve);
    low := bounds.min_value;
    high := bounds.max_value;

    if high - low < 0.001 {
        low -= 0.5;
        high += 0.5;
    }

    pad := (high - low) * 0.15;

    return low - pad, high + pad;
}

timeline_paint :: (ui: *UI_State, node: *Node) {
    view := cast(*Timeline_View) node.paint_data;
    ed := view.ed;

    get(ed.frame_signal);
    get(ed.structure_signal);
    get(view.tick);
    t := theme();
    timeline := *ed.timeline;
    r := node.rect;
    scale := timeline_scale(view);

    draw_rect(ui, r, t.surface, t.radius_small);
    draw_rect(ui, .{ r.x, r.y, r.w, TIMELINE_RULER }, t.surface_raised);

    small := Text_Style.{ font = .SANS, size = t.font_size - 2, color = t.text_muted };

    for second: 0..cast(int) ceil(timeline.view_duration) {
        x := r.x + second * scale;
        draw_rect(ui, .{ x, r.y + TIMELINE_RULER - 6, 1, 6 }, t.text_muted);
        draw_text(ui, x + 3, r.y + 2, tprint("%s", second), small);
    }

    for track, index: timeline.clip.tracks {
        top := r.y + TIMELINE_RULER + index * TIMELINE_LANE;
        lane := UI_Rect.{ r.x, top, r.w, TIMELINE_LANE };

        draw_rect(ui, .{ lane.x, lane.y + lane.h - 1, lane.w, 1 }, t.outline);
        if index == timeline.selected_track draw_rect(ui, lane, with_alpha(t.accent, 0.12));

        curve := *timeline.clip.tracks[index].curve;
        low, high := lane_range(curve);

        // The curve, one column per two pixels.
        if curve.keys.count {
            for step: 0..cast(int) (r.w / 2) {
                time := step * 2 / scale;
                value := evaluate(curve, time);
                y := lane.y + lane.h - 4 - (value - low) / (high - low) * (lane.h - 8);
                draw_rect(ui, .{ r.x + step * 2, y, 2, 2 }, t.accent);
            }
        }

        for key, key_index: curve.keys {
            x := r.x + key.time * scale;
            y := lane.y + lane.h - 4 - (key.value - low) / (high - low) * (lane.h - 8);
            selected := index == timeline.selected_track && key_index == timeline.selected_key;
            draw_rect(ui, .{ x - 4, y - 4, 8, 8 }, ifx selected then t.warning else t.text, 2, 1, t.outline);
        }
    }

    // The playhead.
    x := r.x + timeline.time * scale;

    draw_rect(ui, .{ x, r.y, 2, r.h }, t.error);
}

// The key near a point of the canvas, as (track, key), or (-1, -1).
timeline_key_at :: (view: *Timeline_View, x: float, y: float) -> s32, s32 {
    timeline := *view.ed.timeline;
    scale := timeline_scale(view);
    r := view.node.rect;

    track := cast(s32) floor((y - r.y - TIMELINE_RULER) / TIMELINE_LANE);

    if track < 0 || track >= timeline.clip.tracks.count return -1, -1;

    curve := *timeline.clip.tracks[track].curve;
    low, high := lane_range(curve);
    top := r.y + TIMELINE_RULER + track * TIMELINE_LANE;

    for key, index: curve.keys {
        kx := r.x + key.time * scale;
        ky := top + TIMELINE_LANE - 4 - (key.value - low) / (high - low) * (TIMELINE_LANE - 8);
        if abs(kx - x) <= 6 && abs(ky - y) <= 6 return track, cast(s32) index;
    }

    return track, -1;
}

// Pointer input on the lanes: scrubbing on the ruler, picking and dragging keys.
timeline_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    view := cast(*Timeline_View) data;
    ed := view.ed;
    timeline := *ed.timeline;
    x := ui.input.mouse_x;
    y := ui.input.mouse_y;
    scale := timeline_scale(view);
    time := max((x - node.rect.x) / scale, 0);

    if event.kind == {
        case .MOUSE_DOWN;
            if event.button != .LEFT return;

            if y - node.rect.y < TIMELINE_RULER {
                view.scrubbing = true;
                timeline_scrub(ed, time);
                return;
            }

            track, key := timeline_key_at(view, x, y);

            timeline.selected_track = track;
            timeline.selected_key = key;
            view.dragging_key = key >= 0;
            if track >= 0 && key < 0 timeline_scrub(ed, time);

            set(view.tick, peek(view.tick) + 1);

        case .MOUSE_MOVE;
            if view.scrubbing {
                timeline_scrub(ed, time);
            } else if view.dragging_key {
                curve := *timeline.clip.tracks[timeline.selected_track].curve;
                low, high := lane_range(curve);
                top := node.rect.y + TIMELINE_RULER + timeline.selected_track * TIMELINE_LANE;
                value := low + (top + TIMELINE_LANE - 4 - y) / (TIMELINE_LANE - 8) * (high - low);

                timeline.selected_key = cast(s32) move_key(curve, timeline.selected_key, time, value);
                timeline.dirty = true;
                update_clip_duration(*timeline.clip);
            }

            set(view.tick, peek(view.tick) + 1);

        case .MOUSE_UP;
            view.scrubbing = false;
            view.dragging_key = false;

        case; // keys, text and scrolling are not for the lanes
    }
}

// Double-click on a lane: a key at the pointer.
timeline_double_click :: (view: *Timeline_View) {
    ui := view.node.ui;
    x := ui.input.mouse_x;
    y := ui.input.mouse_y;
    track, _ := timeline_key_at(view, x, y);

    if track < 0 return;

    timeline := *view.ed.timeline;
    curve := *timeline.clip.tracks[track].curve;
    low, high := lane_range(curve);
    top := view.node.rect.y + TIMELINE_RULER + track * TIMELINE_LANE;

    time := max((x - view.node.rect.x) / timeline_scale(view), 0);
    value := low + (top + TIMELINE_LANE - 4 - y) / (TIMELINE_LANE - 8) * (high - low);

    timeline_add_key(view.ed, track, time, value);
}

Track_Pick :: struct {
    ed: *Editor;
    path: string;
}

// The timeline's content for the current structure: the track list and the canvas.
timeline_body :: (ed: *Editor) {
    timeline := *ed.timeline;

    timeline_set_entity(ed, selected_entity(ed));

    for row(.{ gap = 6, grow = 1 }) {
        for column(.{ width = 170, gap = 2 }) {
            for track, index: timeline.clip.tracks {
                pick := scoped_new(Track_Index);
                pick.ed = ed;
                pick.index = index;

                list_item(track.target, index == timeline.selected_track, .{ on_click = handler(pick, (pick: *Track_Index) {
                    pick.ed.timeline.selected_track = cast(s32) pick.index;
                    bump_structure(pick.ed);
                }) });
            }

            menu := scoped_new(Track_Menu);
            menu.ed = ed;
            menu.open = signal(false);

            if !timeline.clip.tracks.count label("No tracks yet", .{ muted = true, size = small_size(), padding = 4 });

            button("Add Track", .{ variant = .SUBTLE, icon = .PLUS, on_click = handler(menu, (menu: *Track_Menu) {
                set(menu.open, !peek(menu.open));
            }) });

            show(menu, (menu: *Track_Menu) -> bool {
                return get(menu.open);
            }, (menu: *Track_Menu) {
                e := menu.ed.timeline.entity;
                if !alive(*menu.ed.game.world, e) return;

                for scroll(.{ height = 200 }) {
                    for path: animatable_paths(*menu.ed.game.world, e) {
                        pick := scoped_new(Track_Pick);
                        pick.ed = menu.ed;
                        pick.path = path;
                        list_item(path, false, .{ on_click = handler(pick, (pick: *Track_Pick) {
                            index := timeline_add_track(pick.ed, pick.path);
                            if index >= 0 pick.ed.timeline.selected_track = cast(s32) index;
                        }) });
                    }
                }
            });
        }

        view := scoped_new(Timeline_View);
        view.ed = ed;
        view.tick = signal(0);

        node := widget(.LEAF, .CUSTOM, .{ grow = 1, min_height = TIMELINE_RULER + TIMELINE_LANE });
        node.pointer = true;
        node.paint = timeline_paint;
        node.paint_data = view;
        node.on_input = .{ timeline_input, view };
        node.on_double_click = handler(view, timeline_double_click);
        view.node = node;
        set_label(node, "timeline");
    }
}

Track_Index :: struct {
    ed: *Editor;
    index: s64;
}

Track_Menu :: struct {
    ed: *Editor;
    open: *Signal(bool);
}

// A time as "1.25 s".
seconds_text :: (seconds: float) -> string {
    hundredths := cast(int) (seconds * 100 + 0.5);
    return tprint("%.% s", hundredths / 100, formatInt(hundredths % 100, minimum_digits = 2));
}

// Builds the timeline pane.
build_timeline_pane :: (ed: *Editor) {
    for column(.{ grow = 1, gap = 4, padding = 6 }) {
        for row(.{ gap = 2, align = .CENTER }) {
            play := button("", .{ variant = .SUBTLE, icon = .PLAY, tooltip = "Play or pause the clip", on_click = handler(ed, (ed: *Editor) {
                ed.timeline.playing = !ed.timeline.playing;
                if ed.timeline.playing && ed.timeline.time >= ed.timeline.clip.duration ed.timeline.time = 0;
            }) });

            set_label(play, "Play timeline");
            rewind := button("", .{ variant = .SUBTLE, icon = .REFRESH, tooltip = "Stop and go back to the start", on_click = handler(ed, (ed: *Editor) {
                ed.timeline.playing = false;
                timeline_restore(ed);
                ed.timeline.time = 0;
            }) });

            set_label(rewind, "Reset");

            vertical_separator();

            add_key := button("", .{ variant = .SUBTLE, icon = .KEYFRAME, tooltip = "Key the selected track here", on_click = handler(ed, (ed: *Editor) {
                timeline_key_here(ed, ed.timeline.selected_track);
            }) });

            set_label(add_key, "Key");
            delete_key := button("", .{ variant = .SUBTLE, icon = .TRASH, tooltip = "Delete the selected key", on_click = handler(ed, (ed: *Editor) {
                timeline_remove_key(ed, ed.timeline.selected_track, ed.timeline.selected_key);
            }) });

            set_label(delete_key, "Delete key");
            remove_track := button("", .{ variant = .SUBTLE, icon = .MINUS, tooltip = "Remove the selected track", on_click = handler(ed, (ed: *Editor) {
                timeline_remove_track(ed, ed.timeline.selected_track);
            }) });

            set_label(remove_track, "Remove track");

            vertical_separator();

            save := button("", .{ variant = .SUBTLE, icon = .SAVE, tooltip = "Save the clip and give it to the entity", on_click = handler(ed, (ed: *Editor) {
                timeline_commit(ed);
            }) });

            set_label(save, "Save clip");

            spacer();

            label(ed, (ed: *Editor) -> string {
                get(ed.frame_signal);
                return tprint("% / %", seconds_text(ed.timeline.time), seconds_text(ed.timeline.clip.duration));
            }, .{ font = .MONO, size = small_size(), muted = true });
        }

        each(ed, (ed: *Editor) -> int {
            get(ed.structure_signal);
            return 1;
        }, (ed: *Editor, index: int) -> u64 {
            return cast(u64) ed.structure_rev;
        }, (ed: *Editor, item: *Each_Item) {
            timeline_body(ed);
        });
    }
}
