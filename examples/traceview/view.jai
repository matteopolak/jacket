// UI declaration and custom, clipped timeline/flame widgets. `build` runs once; the signals in
// `App` carry everything that changes.

// One row of the zone table: a selected-frame statistic and the baseline's calls and total.
Table_Row :: struct {
    stat: Model.Stat;
    base_calls: s64;
    base_total: u64;
}

build :: (app: *App) {
    app.selected = create_signal(app.first_selected);
    app.baseline = create_signal(app.first_baseline);
    app.column = create_signal(Model.Sort_Column.TOTAL);
    app.descending = create_signal(true);
    app.search_version = create_signal(0);
    app.rows_version = create_signal(0);

    on_cleanup(app, (app: *App) {
        array_free(app.rows);
    });

    // Refill the table's rows when the frames, the order or the search change; nothing else runs.
    create_effect(app, refill_rows);

    for column(.{ padding = 12, gap = 8 }) {
        label("Traceview / Iprof", .{ size = 22 });
        label_with(app, (app: *App) -> string {
            return tprint("% frames · % zones · selected % · baseline %", app.trace.frames.count, app.trace.names.count, get(app.selected), get(app.baseline));
        });
        timeline(app);

        for row(.{ gap = 8 }) {
            button("Previous", .{ on_click = handler(app, (app: *App) {
                set(app.selected, max(0, peek(app.selected) - 1));
            }) });
            button("Next", .{ on_click = handler(app, (app: *App) {
                set(app.selected, min(app.trace.frames.count - 1, peek(app.selected) + 1));
            }) });
            button("Use selected as baseline", .{ on_click = handler(app, (app: *App) {
                set(app.baseline, peek(app.selected));
            }) });
            button("Swap frames", .{ on_click = handler(app, (app: *App) {
                selected := peek(app.selected);
                set(app.selected, peek(app.baseline));
                set(app.baseline, selected);
            }) });
        }

        label_with(app, (app: *App) -> string {
            selected := get(app.selected);
            baseline := get(app.baseline);
            selected_ns := app.trace.frames[selected].duration;
            baseline_ns := app.trace.frames[baseline].duration;

            return tprint("Frame %: % ns · baseline %: % ns · Δ % ns — flame view", selected, selected_ns, baseline, baseline_ns, cast(s64) selected_ns - cast(s64) baseline_ns);
        });

        for scroll(.{ height = 210 }) flame(app);

        for row(.{ gap = 8 }) {
            label("Search zones");
            text_field(*app.search, .{ placeholder = "case-sensitive name", grow = 1, on_change = handler(app, search_changed) });
        }

        label("Times in ns; Δ is selected minus baseline. Click a heading to sort.", .{ muted = true });

        for row(.{ gap = 8 }) {
            for name, index: string.["Zone", "Calls", "Self", "Total", "Avg", "Max"] {
                sort := scoped_new(Sort_Button);
                sort.app = app;
                sort.column = cast(Model.Sort_Column) index;
                button(name, .{ width = ifx index == 0 then 160.0 else 100.0, on_click = handler(sort, sort_by) });
            }

            label("Δ calls / total");
        }

        for scroll(.{ grow = 1 }) zone_table(app);
    }
}

// Set the search text from code. The editor reports typing itself; this is for everything else.
set_search :: (app: *App, text: string) {
    set_contents(*app.search, text);
    search_changed(app);
}

search_changed :: (app: *App) {
    set(app.search_version, peek(app.search_version) + 1);
}

Sort_Button :: struct {
    app: *App;
    column: Model.Sort_Column;
}

sort_by :: (sort: *Sort_Button) {
    app := sort.app;

    if peek(app.column) == sort.column {
        set(app.descending, !peek(app.descending));
    } else {
        set(app.column, sort.column);
        set(app.descending, sort.column != .NAME);
    }
}

// Rebuild `app.rows` from the selected and baseline frames, the sort order and the search.
refill_rows :: (app: *App) {
    selected := Model.statistics(*app.trace, get(app.selected), contents(*app.search), get(app.column), get(app.descending), include_empty = true);
    baseline := Model.statistics(*app.trace, get(app.baseline));

    get(app.search_version);

    defer array_free(selected);
    defer array_free(baseline);
    app.rows.count = 0;

    for stat: selected {
        base: Model.Stat;
        for baseline if it.zone == stat.zone base = it;
        if stat.calls == 0 && base.calls == 0 continue;

        array_add(*app.rows, .{ stat, base.calls, base.total });
    }

    set(app.rows_version, peek(app.rows_version) + 1);
}

Timeline :: struct {
    app: *App;
    node: *Node;
}

timeline :: (app: *App) {
    node := widget(.LEAF, .CUSTOM, .{ height = 90 });

    set_label(node, "Frame timeline");
    node.pointer = true;
    node.paint = paint_timeline;
    node.paint_data = app;

    line := scoped_new(Timeline);
    line.app = app;
    line.node = node;
    node.on_click = handler(line, (line: *Timeline) {
        app := line.app;
        rect := line.node.rect;

        if rect.w <= 0 return;

        fraction := (current_ui().input.mouse_x - rect.x) / rect.w;

        set(app.selected, clamp(cast(s64) (fraction * cast(float) app.trace.frames.count), 0, app.trace.frames.count - 1));
    });
}

paint_timeline :: (ui: *UI_State, node: *Node) {
    app := cast(*App) node.paint_data;
    selected := get(app.selected);
    baseline := get(app.baseline);
    r := node.rect;

    push_clip(ui, r);
    defer pop_clip(ui);
    draw_rect(ui, r, rgb(24, 28, 36));
    width := r.w / cast(float) app.trace.frames.count;

    for index: 0..app.trace.frames.count - 1 {
        height := max(2.0, cast(float) Model.frame_height(*app.trace, index) * (r.h - 18));
        color := ifx index == selected then rgb(76, 181, 245) else rgb(85, 110, 145);

        if index == baseline && index != selected color = rgb(226, 174, 70);

        draw_rect(ui, .{ r.x + cast(float) index * width + 1, r.y + r.h - height, max(1.0, width - 2), height }, color);
        if width > 35 draw_text(ui, r.x + cast(float) index * width + 3, r.y, tprint("%", index), .{ size = 12, color = rgb(240, 240, 240) });
    }
}

flame :: (app: *App) {
    node := widget(.LEAF, .CUSTOM, .{});

    set_label(node, "Flame view");
    node.paint = paint_flame;
    node.measure = measure_flame;
    node.paint_data = app;
}

// The flame view is as tall as the selected frame's deepest call.
measure_flame :: (ui: *UI_State, node: *Node) -> Vector2 {
    app := cast(*App) node.paint_data;
    boxes := Model.flame_layout(*app.trace.frames[get(app.selected)]);

    defer array_free(boxes);
    depth: s64;
    for boxes depth = max(depth, it.depth);

    return .{ 0, cast(float) (depth + 1) * 28 };
}

paint_flame :: (ui: *UI_State, node: *Node) {
    app := cast(*App) node.paint_data;
    current := *app.trace.frames[get(app.selected)];
    boxes := Model.flame_layout(current);

    defer array_free(boxes);
    push_clip(ui, node.rect);
    defer pop_clip(ui);

    for box: boxes {
        span := current.spans[box.span];
        rect := UI_Rect.{ node.rect.x + cast(float) box.x * node.rect.w, node.rect.y + cast(float) box.depth * 28, cast(float) box.width * node.rect.w, 26 };
        color := rgb(cast(u8) (100 + span.zone * 37 % 130), cast(u8) (80 + span.zone * 19 % 110), 65);

        draw_rect(ui, rect, color, 2);

        if rect.w > 20 {
            push_clip(ui, rect);
            draw_text(ui, rect.x + 4, rect.y + 4, app.trace.names[span.zone], .{ size = 12, color = rgb(255, 255, 255) });
            pop_clip(ui);
        }
    }
}

// One row per zone, keyed by the zone so a re-sort moves rows instead of rebuilding them.
zone_table :: (app: *App) {
    each(app, (app: *App) -> int {
        get(app.rows_version);
        return app.rows.count;
    }, (app: *App, index: int) -> u64 {
        return cast(u64) app.rows[index].stat.zone;
    }, (app: *App, item: *Each_Item) {
        for row(.{ gap = 8 }) {
            for 0..5 cell(app, item, it, ifx it == 0 then 160.0 else 100.0);
            cell(app, item, 6, 0);
        }
    });
}

Cell :: struct {
    app: *App;
    index: *Signal(int);
    column: int;
}

// One text cell of a row; it follows the row's position and the table's contents.
cell :: (app: *App, item: *Each_Item, column: int, width: float) {
    data := scoped_new(Cell);
    data.app = app;
    data.index = item.index;
    data.column = column;

    node := label_with(data, cell_text);

    if width > 0 {
        style := node.style;
        style.width = width;
        set_style(node, style);
    }
}

cell_text :: (cell: *Cell) -> string {
    app := cell.app;

    get(app.rows_version);
    index := get(cell.index);
    if index >= app.rows.count return "";

    row := app.rows[index];
    stat := row.stat;

    if cell.column == {
        case 0; return app.trace.names[stat.zone];
        case 1; return tprint("%", stat.calls);
        case 2; return tprint("%", stat.self_ns);
        case 3; return tprint("%", stat.total);
        case 4; return tprint("%", cast(u64) stat.average);
        case 5; return tprint("%", stat.maximum);
        case; return tprint("% / %", stat.calls - row.base_calls, cast(s64) stat.total - cast(s64) row.base_total);
    }
}
