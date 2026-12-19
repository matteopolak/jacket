// The profiler pane: graphs of frame time, draw calls, allocations and memory over the engine
// profiler's history, the counters of the last frame, and the last frame's zones as a tree.
// The data comes from `game.profiler`; the renderer's and the memory system's numbers are
// already counters there, so the pane only reads.

// A series the graphs can show.
Profiler_Series :: enum u8 {
    FRAME_MS;
    GPU_MS;
    DRAWS;
    TRIANGLES;
    ALLOCATIONS;
    ALLOCATED_BYTES;
    FRAME_ARENA_BYTES;
    ENTITIES_UPDATED;
    PHYSICS_CONTACTS;
}

// A series' title.
series_title :: (series: Profiler_Series) -> string {
    if series == {
        case .FRAME_MS; return "Frame time (ms)";
        case .GPU_MS; return "GPU time (ms)";
        case .DRAWS; return "Draw calls";
        case .TRIANGLES; return "Triangles";
        case .ALLOCATIONS; return "Allocations";
        case .ALLOCATED_BYTES; return "Allocated bytes";
        case .FRAME_ARENA_BYTES; return "Frame arena bytes";
        case .ENTITIES_UPDATED; return "Entities updated";
        case .PHYSICS_CONTACTS; return "Physics contacts";
    }

    return "";
}

// The value of a series in one finished frame.
series_value :: (frame: *Frame_Record, series: Profiler_Series) -> float {
    if series == {
        case .FRAME_MS; return cast(float) (frame.duration * 1000);
        case .GPU_MS; return cast(float) (frame.gpu_duration * 1000);
        case .DRAWS; return cast(float) frame.counters[Counter.DRAWS];
        case .TRIANGLES; return cast(float) frame.counters[Counter.TRIANGLES];
        case .ALLOCATIONS; return cast(float) frame.counters[Counter.ALLOCATIONS];
        case .ALLOCATED_BYTES; return cast(float) frame.counters[Counter.ALLOCATED_BYTES];
        case .FRAME_ARENA_BYTES; return cast(float) frame.counters[Counter.FRAME_ARENA_BYTES];
        case .ENTITIES_UPDATED; return cast(float) frame.counters[Counter.ENTITIES_UPDATED];
        case .PHYSICS_CONTACTS; return cast(float) frame.counters[Counter.PHYSICS_CONTACTS];
    }

    return 0;
}

// The last `frames` values of a series, oldest first (temporary storage).
profiler_series :: (ed: *Editor, series: Profiler_Series, frames := 120) -> [..] float {
    values: [..] float;
    values.allocator = temp;

    for frame: recent_frames(*ed.game.profiler, frames) array_add(*values, series_value(frame, series));
    return values;
}

// The counters of the last finished frame as text lines "draws: 12 (mean 11.5, min 9, max 14)"
// (temporary storage). Counters that were zero over the whole window are left out.
profiler_counter_lines :: (ed: *Editor) -> [..] string {
    lines: [..] string;
    lines.allocator = temp;

    frame := last_frame(*ed.game.profiler);
    if !frame return lines;

    for counter: enum_values_as_s64(Counter) {
        c := cast(Counter) counter;
        mean, low, high := counter_stats(*ed.game.profiler, c, 60);
        if high == 0 && low == 0 continue;

        array_add(*lines, tprint("%: % (mean %, min %, max %)", counter_label(c), frame.counters[c], formatFloat(mean, trailing_width = 1), low, high));
    }

    return lines;
}

// The last frame's zones as indented text lines "  scene graph  0.12 ms" (temporary storage).
profiler_zone_lines :: (ed: *Editor) -> [..] string {
    lines: [..] string;
    lines.allocator = temp;

    frame := last_frame(*ed.game.profiler);
    if !frame return lines;

    for zone: frame.zones {
        indent := "";
        for 1..zone.depth indent = tprint("%  ", indent);
        array_add(*lines, tprint("%% %  % ms", indent, ifx zone.gpu then "[gpu] " else "", zone.name, formatFloat(zone.duration * 1000, trailing_width = 3)));
    }

    return lines;
}

Graph_Data :: struct {
    ed: *Editor;
    series: Profiler_Series;
}

// A series' tint: colour sprinkled by kind (time, rendering, memory, simulation).
series_tint :: (series: Profiler_Series) -> Color {
    if #complete series == {
        case .FRAME_MS; #through;
        case .GPU_MS; return TINT_PHYSICS;
        case .DRAWS; #through;
        case .TRIANGLES; return TINT_MESH;
        case .ALLOCATIONS; #through;
        case .ALLOCATED_BYTES; #through;
        case .FRAME_ARENA_BYTES; return TINT_SCRIPT;
        case .ENTITIES_UPDATED; #through;
        case .PHYSICS_CONTACTS; return TINT_LIGHT;
    }
}

// A value as short text: "12", "3.4", "1.2k", "5.6M".
short_number :: (value: float) -> string {
    if value >= 1_000_000 return tprint("%M", formatFloat(value / 1_000_000, trailing_width = 1, zero_removal = .YES));
    if value >= 10_000 return tprint("%k", formatFloat(value / 1_000, trailing_width = 1, zero_removal = .YES));
    if value == floor(value) return tprint("%", cast(s64) value);
    return tprint("%", formatFloat(value, trailing_width = 2, zero_removal = .YES));
}

graph_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Graph_Data) node.paint_data;

    get(data.ed.frame_signal);
    t := theme();
    r := node.rect;
    tint := series_tint(data.series);

    draw_rect(ui, r, with_alpha(t.text, 0.03), 6);

    values := profiler_series(data.ed, data.series, 120);
    peak := 0.0001;

    for values peak = max(peak, it);

    // Title and peak on top, the newest value large on the right.
    title := Text_Style.{ font = .SANS, size = t.font_size - 1, color = t.text_muted };

    draw_text(ui, r.x + 10, r.y + 8, series_title(data.series), title);

    latest := ifx values.count then values[values.count - 1] else 0.0;
    big := Text_Style.{ font = .SANS, size = t.font_size + 3, color = t.text };
    value_text := short_number(latest);

    draw_text(ui, r.x + r.w - 10 - text_width(*ui.text, value_text, big), r.y + 6, value_text, big);

    small := Text_Style.{ font = .SANS, size = t.font_size - 2, color = faded(t.text_muted, 0.8) };

    draw_text(ui, r.x + 10, r.y + 26, tprint("peak %", short_number(peak)), small);

    // The bars: the history in the series' tint, the newest one brightest.
    plot := UI_Rect.{ r.x + 8, r.y + 44, r.w - 16, r.h - 52 };
    bar := plot.w / 120.0;

    for value, index: values {
        height := max(plot.h * value / peak, 1);
        x := plot.x + (index + 120 - values.count) * bar;
        newest := index == values.count - 1;
        draw_rect(ui, .{ x, plot.y + plot.h - height, max(bar - 1, 1), height }, with_alpha(tint, ifx newest then 0.95 else 0.45), 1);
    }
}

graph :: (ed: *Editor, series: Profiler_Series) {
    data := scoped_new(Graph_Data);
    data.ed = ed;
    data.series = series;

    node := widget(.LEAF, .CUSTOM, .{ height = 96, grow = 1, min_width = 160 });
    node.paint = graph_paint;
    node.paint_data = data;
    set_label(node, series_title(series));
}

Lines_Data :: struct {
    ed: *Editor;
    zones: bool;
}

lines_of :: (data: *Lines_Data) -> [..] string {
    get(data.ed.frame_signal);
    return ifx data.zones then profiler_zone_lines(data.ed) else profiler_counter_lines(data.ed);
}

lines_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Lines_Data) node.paint_data;
    t := theme();
    style := Text_Style.{ font = .MONO, size = t.mono_size, color = t.text };

    for lines_of(data) draw_text(ui, node.rect.x + 2, node.rect.y + it_index * (t.mono_size + 4), it, style);
}

lines_measure :: (ui: *UI_State, node: *Node) -> Vec2 {
    data := cast(*Lines_Data) node.paint_data;
    return .{ 0, max(lines_of(data).count, 1) * (theme().mono_size + 4) };
}

// Several lines of text that follow the frame (a label is one line, so this is a painted leaf).
live_text :: (ed: *Editor, zones: bool) {
    data := scoped_new(Lines_Data);
    data.ed = ed;
    data.zones = zones;

    node := widget(.LEAF, .CUSTOM, .{});
    node.paint = lines_paint;
    node.measure = lines_measure;
    node.paint_data = data;
}

// Builds the profiler pane: graphs side by side, then the last frame's counters and zones.
build_profiler_pane :: (ed: *Editor) {
    t := theme();

    for scroll(.{ grow = 1 }) {
        for column(.{ gap = 8, padding = 8 }) {
            for row(.{ gap = 4, align = .CENTER }) {
                pause := button("", .{ variant = .SUBTLE, icon = .PAUSE, tooltip = "Pause or resume recording", on_click = handler(ed, (ed: *Editor) {
                    ed.game.profiler.paused = !ed.game.profiler.paused;
                    bump_structure(ed);
                }) });

                set_label(pause, "Pause recording");

                label(ed, (ed: *Editor) -> string {
                    get(ed.structure_signal);
                    return ifx ed.game.profiler.paused then "Paused" else "Recording the last 120 frames";
                }, .{ muted = true, size = small_size(), grow = 1 });
            }

            for row(.{ gap = 8 }) {
                graph(ed, .FRAME_MS);
                graph(ed, .DRAWS);
                graph(ed, .ENTITIES_UPDATED);
            }

            for row(.{ gap = 8 }) {
                graph(ed, .ALLOCATIONS);
                graph(ed, .ALLOCATED_BYTES);
                graph(ed, .FRAME_ARENA_BYTES);
            }

            for row(.{ gap = 8 }) {
                for column(.{ grow = 1 }) {
                    for section_card() {
                        section_header("Counters", .INFO, t.text_muted);
                        for section_body() live_text(ed, false);
                    }
                }

                for column(.{ grow = 1 }) {
                    for section_card() {
                        section_header("Zones (last frame)", .KEYFRAME, t.text_muted);
                        for section_body() live_text(ed, true);
                    }
                }
            }
        }
    }
}
