// The display list and painting the tree into it. A frame's display list is a flat array of
// rectangles, glyph quads and clip changes in points; the renderer turns it into GPU draws.

// What a display list entry draws.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_rect(*ui, .{ 0, 0, 10, 10 }, rgb(255, 0, 0));
// assert(ui.draw.cmds[0].kind == .RECT);
// ```
Draw_Kind :: enum u8 {
    RECT; // a filled, optionally rounded and bordered rectangle
    IMAGE; // an RGBA8 raster, borrowed until rendering finishes
    GLYPH; // a quad sampling the glyph atlas, tinted with `color`
    CLIP; // sets the clip rectangle for what follows
    CLIP_RESTORE; // inside a node's own drawing: back to the clip in force around the node
}

// One display list entry.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_rect(*ui, .{ 5, 5, 20, 10 }, rgb(0, 255, 0), radius = 4);
// cmd := ui.draw.cmds[0];
// assert(cmd.rect.w == 20 && cmd.radius == 4);
// ```
Draw_Cmd :: struct {
    kind: Draw_Kind;
    rect: UI_Rect;
    color: Color;
    border_color: Color;
    radius: float;
    border: float;
    image: Image; // borrowed RGBA8 pixels for IMAGE
    uv: Vector4; // u0, v0, u1, v1 for a glyph
}

// The display list of a frame plus the clip stack used while building it. The frame's list is put
// together from the drawing each node keeps, so only nodes that changed record again.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(ui.draw.cmds.count == 0);
// ```
Draw_List :: struct {
    cmds: [..] Draw_Cmd;
    clips: [..] UI_Rect;
}

// Release the display list.
//
// - list: the display list to release.
//
// ```jai
// list: Draw_List;
// free(*list);
// ```
free :: (list: *Draw_List) {
    array_free(list.cmds);
    array_free(list.clips);
}

// Empty the display list for a new frame.
//
// - list: the display list to empty. Its memory is kept.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_rect(*ui, .{ 0, 0, 10, 10 }, rgb(255, 0, 0));
// reset_draw_list(*ui.draw);
// assert(ui.draw.cmds.count == 0);
// ```
reset_draw_list :: (list: *Draw_List) {
    array_reset(*list.cmds);
    array_reset(*list.clips);
}

// Fill `rect` with `color`; `radius` rounds the corners and `border` draws an outline inside.
//
// - ui: the UI whose display list gets the entry.
// - rect: the area to fill, in points.
// - color: the fill colour.
// - radius: corner radius in points.
// - border: outline width in points.
// - border_color: outline colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_rect(*ui, .{ 10, 10, 100, 40 }, rgb(40, 40, 60), radius = 6, border = 1, border_color = rgb(90, 90, 120));
// assert(ui.draw.cmds.count == 1);
// ```
draw_rect :: (ui: *UI_State, rect: UI_Rect, color: Color, radius: float = 0, border: float = 0, border_color: Color = .{}) {
    if rect.w <= 0 || rect.h <= 0 return;
    if color.w <= 0 && (border <= 0 || border_color.w <= 0) return;

    array_add(sink_of(ui), .{ kind = .RECT, rect = rect, color = color, border_color = border_color, radius = radius, border = border });
}

// Draw one line of `text` with its top left at (`x`, `y`) and return its width in points.
//
// - ui: the UI whose display list gets the glyphs.
// - x: left edge of the line.
// - y: top edge of the line.
// - text: the UTF-8 text. Control characters other than tab are skipped.
// - style: font, size and colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// width := draw_text(*ui, 10, 10, "hello", .{ size = 10 });
// assert(width == 30);
// ```
draw_text :: (ui: *UI_State, x: float, y: float, text: string, style: Text_Style) -> float {
    metrics := font_metrics(*ui.text, style.font, style.size);
    return draw_text_baseline(ui, x, y + metrics.ascent, text, style);
}

// Draw one line of `text` with its baseline at `baseline`, returning its width in points.
//
// - ui: the UI whose display list gets the glyphs.
// - x: left edge of the line.
// - baseline: vertical position of the baseline.
// - text: the UTF-8 text. Control characters other than tab are skipped.
// - style: font, size and colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// width := draw_text_baseline(*ui, 10, 30, "hello", .{ size = 10 });
// assert(width == 30);
// ```
draw_text_baseline :: (ui: *UI_State, x: float, baseline: float, text: string, style: Text_Style) -> float {
    scale := ui.text.scale;
    run := shaped_run(*ui.text, text, style);

    for run.glyphs {
        glyph := it.glyph;
        pen := x + it.x;

        px := round_half_up(pen * scale + glyph.left);
        py := round_half_up(baseline * scale - glyph.top);
        rect := UI_Rect.{ px / scale, py / scale, glyph.width / scale, glyph.height / scale };

        array_add(sink_of(ui), .{ kind = .GLYPH, rect = rect, color = style.color, uv = .{ glyph.u0, glyph.v0, glyph.u1, glyph.v1 } });
    }

    return run.drawn;
}

// Restrict drawing to `rect` (intersected with the clip already in force) until `pop_clip`.
//
// - ui: the UI whose display list gets the clip.
// - rect: the area to keep, in points.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_clip(*ui, .{ 0, 0, 50, 50 });
// draw_rect(*ui, .{ 0, 0, 100, 100 }, rgb(255, 255, 255));
// pop_clip(*ui);
// ```
push_clip :: (ui: *UI_State, rect: UI_Rect) {
    current := rect;
    if ui.local_clips.count current = intersect(current, ui.local_clips[ui.local_clips.count - 1]);

    array_add(*ui.local_clips, current);
    array_add(sink_of(ui), .{ kind = .CLIP, rect = current });
}

// End the innermost `push_clip`.
//
// - ui: the UI whose innermost clip to end.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_clip(*ui, .{ 0, 0, 50, 50 });
// pop_clip(*ui);
// ```
pop_clip :: (ui: *UI_State) {
    if !ui.local_clips.count return;

    pop(*ui.local_clips);

    if ui.local_clips.count {
        array_add(sink_of(ui), .{ kind = .CLIP, rect = ui.local_clips[ui.local_clips.count - 1] });
    } else if ui.sink {
        // Recording a node: the clip around the node is not known yet.
        array_add(ui.sink, .{ kind = .CLIP_RESTORE });
    } else {
        array_add(*ui.draw.cmds, .{ kind = .CLIP, rect = .{ 0, 0, ui.size.x, ui.size.y } });
    }
}

#scope_module

sink_of :: (ui: *UI_State) -> *[..] Draw_Cmd {
    if ui.sink return ui.sink;
    return *ui.draw.cmds;
}

// Record again every node whose drawing is stale, then put the frame's display list together from
// the drawing of all nodes. Returns whether anything was recorded.
paint_tree :: (ui: *UI_State) -> bool {
    if !ui.paint_pending return false;

    ui.paint_pending = false;

    dirty := ui.dirty_paint;
    empty: [..] *Node;

    ui.dirty_paint = empty;

    for dirty {
        it.paint_dirty = false;
        record_node(ui, it);
    }

    // Nodes that changed what they draw, and nothing else, are written over their old commands in
    // the list. Anything that changes the shape of the list puts it together again.
    if ui.draw_stale || ui.draw_size != ui.size || !patch_display_list(ui, dirty) assemble(ui);

    array_free(dirty);
    ui.stats.frames_drawn += 1;

    return true;
}

record_node :: (ui: *UI_State, node: *Node) {
    style := node.style;

    array_reset_keeping_memory(*node.cmds);
    array_reset(*ui.local_clips);
    ui.sink = *node.cmds;
    ui.stats.nodes_painted += 1;

    if style.background.w > 0 || style.border > 0 {
        draw_rect(ui, node.rect, style.background, style.radius, style.border, style.border_color);
    }

    if node.kind == .TEXT {
        pad := style.padding;
        draw_text(ui, node.rect.x + pad + style.padding_x, node.rect.y + pad + style.padding_y, node.text, node.text_style);
    } else if node.kind == .LEAF && node.paint {
        if !node.paint_watch {
            node.paint_watch = create_watch(node, (node: *Node) {
                invalidate_paint(node);
            });
        }

        watch_begin(node.paint_watch);
        node.paint(ui, node);
        watch_end(node.paint_watch);
    }

    ui.sink = null;
    array_reset(*ui.local_clips);
}

// Write the new commands of each node in `dirty` over its old ones. Returns false, having written
// nothing, when that cannot be done: a node that clips (its clip commands and its children's depend
// on its rectangle), or one that now draws a different number of commands.
patch_display_list :: (ui: *UI_State, dirty: [] *Node) -> bool {
    for dirty {
        if it.style.clip || it.scrolls || it.placed_len != it.cmds.count return false;
    }

    for dirty {
        clip := clip_around(ui, it);

        for cmd, i: it.cmds {
            written := cmd;
            if cmd.kind == .CLIP_RESTORE written = .{ kind = .CLIP, rect = clip };

            ui.draw.cmds[it.cmd_start + i] = written;
            ui.stats.commands_written += 1;
        }
    }

    return true;
}

// The clip the commands of `node` are drawn under: the clips of its ancestors, innermost last.
clip_around :: (ui: *UI_State, node: *Node) -> UI_Rect {
    chain: [..] *Node;
    chain.allocator = temp;

    parent := node.parent;

    while parent {
        array_add(*chain, parent);
        parent = parent.parent;
    }

    rect := UI_Rect.{ 0, 0, ui.size.x, ui.size.y };
    clipped := false;

    for < chain {
        if !(it.style.clip || it.scrolls) continue;

        rect = ifx clipped then intersect(it.rect, rect) else it.rect;
        clipped = true;
    }

    return rect;
}

assemble :: (ui: *UI_State) {
    ui.draw_stale = false;
    ui.draw_size = ui.size;
    reset_draw_list(*ui.draw);
    array_add(*ui.draw.cmds, .{ kind = .CLIP, rect = .{ 0, 0, ui.size.x, ui.size.y } });

    assemble_node(ui, ui.root);
}

assemble_node :: (ui: *UI_State, node: *Node) {
    list := *ui.draw;

    ui.stats.nodes_assembled += 1;
    node.cmd_start = list.cmds.count;
    node.placed_len = node.cmds.count;
    ui.stats.commands_written += node.cmds.count;

    for cmd: node.cmds {
        if cmd.kind != .CLIP_RESTORE {
            array_add(*list.cmds, cmd);
            continue;
        }

        rect := UI_Rect.{ 0, 0, ui.size.x, ui.size.y };
        if list.clips.count rect = list.clips[list.clips.count - 1];

        array_add(*list.cmds, .{ kind = .CLIP, rect = rect });
    }

    clip := node.style.clip || node.scrolls;

    if clip {
        current := node.rect;
        if list.clips.count current = intersect(current, list.clips[list.clips.count - 1]);

        array_add(*list.clips, current);
        array_add(*list.cmds, .{ kind = .CLIP, rect = current });
    }

    for node.children assemble_node(ui, it);

    if clip {
        pop(*list.clips);

        rect := UI_Rect.{ 0, 0, ui.size.x, ui.size.y };
        if list.clips.count rect = list.clips[list.clips.count - 1];

        array_add(*list.cmds, .{ kind = .CLIP, rect = rect });
    }
}

#scope_export

// Draw borrowed, straight-alpha RGBA8 pixels stretched into `rect`. Keep the pixels alive until
// presentation or readback finishes. Clipping and logical display scaling apply as for rectangles.
//
// ```jai
// Raster :: #import "Extensions/Image";
// image := Raster.make_image(2, 2, .RGBA8);
// defer Raster.free(*image);
// ui := headless();
// defer free(*ui);
// draw_image(*ui, .{ 0, 0, 20, 20 }, image);
// ```
draw_image :: (ui: *UI_State, rect: UI_Rect, image: Image) {
    if rect.w <= 0 || rect.h <= 0 || image.width <= 0 || image.height <= 0 return;
    if image.format != .RGBA8 || image.pixels.count != cast(s64) image.width * image.height * 4 return;
    array_add(sink_of(ui), .{ kind = .IMAGE, rect = rect, image = image, color = .{ 1, 1, 1, 1 }, uv = .{ 0, 0, 1, 1 } });
}
