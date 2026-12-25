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
    GPU_VIEW; // a texture view the app rendered on the UI's GPU, shown opaque and stretched into `rect`
    LINE; // a thick anti-aliased segment with round ends: `uv` is x0, y0, x1, y1 and `radius` half the width
    ARC; // a stroked circle or arc: `uv` is centre x, y, radius, half the width; `radius` the start angle and `border` the sweep
    ELLIPSE; // `uv` is centre x, y, radius x, y; `border` is the outline width (0 fills it)
    POLYGON; // a filled convex polygon of `radius` vertices, which the POLYGON_DATA entries after it hold
    GRADIENT; // a RECT filled from `color` to `color2` along the angle in `uv.x`
    SHADOW; // a soft shadow of the rounded rectangle in `uv` (x, y, width, height), fading over `border` points; `rect` is the area it covers
    POLYGON_DATA; // up to 8 vertices of the polygon before it, packed into `rect`, `uv`, `color` and `border_color`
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
    color2: Color; // the end colour of a GRADIENT
    border_color: Color;
    radius: float;
    border: float;
    image: Image; // borrowed RGBA8 pixels for IMAGE
    uv: Vec4; // u0, v0, u1, v1 for a glyph
    version: u64; // IMAGE: changes when the pixels do (0: the renderer compares the pixels)
    view: WGPUTextureView; // the texture to draw for GPU_VIEW; the app keeps it alive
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
    if color.a <= 0 && (border <= 0 || border_color.a <= 0) return;

    array_add(sink_of(ui), .{ kind = .RECT, rect = pixel_rect(ui, rect), color = color, border_color = border_color, radius = radius, border = border });
}

// `rect` with its edges moved to the nearest whole device pixels. A box whose edge falls between
// pixels draws that edge's border as two faint rows while the other edges stay crisp, and its
// rounded corners then show as bright hooks; snapping keeps every edge the same.
pixel_rect :: (ui: *UI_State, rect: UI_Rect) -> UI_Rect {
    scale := ui.text.scale;
    if scale <= 0 return rect;

    x0 := round_half_up(rect.x * scale) / scale;
    y0 := round_half_up(rect.y * scale) / scale;
    x1 := round_half_up((rect.x + rect.w) * scale) / scale;
    y1 := round_half_up((rect.y + rect.h) * scale) / scale;

    // Never round a thin box away.
    if x1 <= x0 x1 = x0 + 1 / scale;
    if y1 <= y0 y1 = y0 + 1 / scale;

    return .{ x0, y0, x1 - x0, y1 - y0 };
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
    run := shaped_run(*ui.text, text, style);

    for run.glyphs add_glyph(ui, x, baseline, it, style.color);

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

// The shadow, fill, border, highlight and focus ring of a rectangle with `style`.
paint_box :: (ui: *UI_State, rect: UI_Rect, style: Node_Style) {
    shadow := style.shadow;

    if shadow.color.a > 0 draw_shadow(ui, rect, style.radius, shadow.blur, shadow.color, shadow.offset_x, shadow.offset_y, shadow.spread);

    if style.gradient.a > 0 {
        draw_rect_gradient(ui, rect, style.background, style.gradient, style.gradient_angle, style.radius, style.border, style.border_color);
    } else if style.background.a > 0 || style.border > 0 {
        draw_rect(ui, rect, style.background, style.radius, style.border, style.border_color);
    }

    if style.highlight.a > 0 {
        inset := min(style.radius * 0.7, rect.w / 4);
        draw_rect(ui, .{ rect.x + inset, rect.y + style.border, rect.w - 2 * inset, ifx style.highlight_width > 0 then style.highlight_width else 1.0 }, style.highlight);
    }

    if style.outline.a > 0 && style.outline_width > 0 {
        reach := style.outline_offset + style.outline_width;
        ring := UI_Rect.{ rect.x - reach, rect.y - reach, rect.w + 2 * reach, rect.h + 2 * reach };
        draw_rect(ui, ring, .{}, style.radius + reach, style.outline_width, style.outline);
    }
}

record_node :: (ui: *UI_State, node: *Node) {
    style := node.style;

    array_reset_keeping_memory(*node.cmds);
    array_reset_keeping_memory(*node.edge_cmds);
    array_reset(*ui.local_clips);
    ui.sink = *node.cmds;
    ui.stats.nodes_painted += 1;

    // The outline of a node that clips is drawn once its children have been, so what they paint stays inside it.
    over := style.clip && style.border > 0 && style.border_color.a > 0;

    if over {
        style.border = 0;
        paint_box(ui, node.rect, style);

        ui.sink = *node.edge_cmds;
        draw_rect(ui, node.rect, .{}, node.style.radius, node.style.border, node.style.border_color);
        ui.sink = *node.cmds;
    } else paint_box(ui, node.rect, style);

    if node.kind == .TEXT {
        pad := style.padding;
        x := node.rect.x + pad + style.padding_x;
        y := node.rect.y + pad + style.padding_y + optical_shift(ui, node.text_style);
        line_height := font_metrics(*ui.text, node.text_style.font, node.text_style.size).line_height;
        lines: [] string;

        if node.wrap_width > 0 lines = wrapped_lines(ui, node);

        // A button made taller than its label, as by the row it is in, keeps the label in its middle.
        if node.role == .BUTTON y += max(0, (node.rect.h - line_height * max(lines.count, 1)) / 2 - pad - style.padding_y);

        if node.wrap_width > 0 {
            for lines draw_text(ui, x, y + line_height * it_index, it, node.text_style);
        } else {
            shown := node.text;
            if !node.no_elide shown = fit_text(ui, node, node.text);
            draw_text(ui, x, y, shown, node.text_style);
        }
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

        if inherited_opacity(it) != 1 return false;
    }

    for dirty {
        clip := clip_around(ui, it);

        for cmd, i: it.cmds {
            ui.draw.cmds[it.cmd_start + i] = clipped_to(cmd, clip);
            ui.stats.commands_written += 1;
        }
    }

    return true;
}

// A node's own command as the frame's list holds it: its clips stay inside `around`, the clip in force
// around the node, and the end of one goes back to it.
clipped_to :: (cmd: Draw_Cmd, around: UI_Rect) -> Draw_Cmd {
    if cmd.kind == .CLIP_RESTORE return .{ kind = .CLIP, rect = around };

    result := cmd;
    if cmd.kind == .CLIP result.rect = intersect(cmd.rect, around);

    return result;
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

    assemble_node(ui, ui.root, 1);
    if ui.overlay_root assemble_node(ui, ui.overlay_root, 1);
}

// The strength a node is drawn with: its own opacity (0 means opaque) times that of its ancestors.
own_opacity :: (node: *Node) -> float {
    value := node.style.opacity;
    if value <= 0 || value >= 1 return 1;
    return value;
}

inherited_opacity :: (node: *Node) -> float {
    opacity := 1.0;

    while node {
        opacity *= own_opacity(node);
        node = node.parent;
    }

    return opacity;
}

// `cmd` drawn at `opacity`. Polygon data holds vertices, not colours, so it is left alone.
faded :: (cmd: Draw_Cmd, opacity: float) -> Draw_Cmd {
    if opacity == 1 || cmd.kind == .POLYGON_DATA || cmd.kind == .CLIP || cmd.kind == .CLIP_RESTORE || cmd.kind == .IMAGE || cmd.kind == .GPU_VIEW return cmd;

    result := cmd;
    result.color.a *= opacity;
    result.color2.a *= opacity;
    result.border_color.a *= opacity;

    return result;
}

assemble_node :: (ui: *UI_State, node: *Node, parent_opacity: float) {
    list := *ui.draw;
    opacity := parent_opacity * own_opacity(node);

    ui.stats.nodes_assembled += 1;
    node.cmd_start = list.cmds.count;
    node.placed_len = node.cmds.count;
    ui.stats.commands_written += node.cmds.count;

    around := UI_Rect.{ 0, 0, ui.size.x, ui.size.y };
    if list.clips.count around = list.clips[list.clips.count - 1];

    for cmd: node.cmds array_add(*list.cmds, faded(clipped_to(cmd, around), opacity));

    clip := node.style.clip || node.scrolls;

    if clip {
        current := node.rect;
        if list.clips.count current = intersect(current, list.clips[list.clips.count - 1]);

        array_add(*list.clips, current);
        array_add(*list.cmds, .{ kind = .CLIP, rect = current });
    }

    for node.children assemble_node(ui, it, opacity);

    if node.scrolls scroll_thumb(ui, node, opacity);

    if clip {
        pop(*list.clips);

        rect := UI_Rect.{ 0, 0, ui.size.x, ui.size.y };
        if list.clips.count rect = list.clips[list.clips.count - 1];

        array_add(*list.cmds, .{ kind = .CLIP, rect = rect });
    }

    for node.edge_cmds array_add(*list.cmds, faded(it, opacity));
}

// The thin, rounded, translucent thumb that shows where a scroll container's view sits in its
// content. It draws over the content's edge and only when the content overflows.
scroll_thumb :: (ui: *UI_State, node: *Node, opacity: float) {
    if !node.bars return;

    horizontal := node.axis == .HORIZONTAL;
    vertical_rects, horizontal_rects := container_bar_rects(node);
    which := ifx horizontal then 1 else 0;
    bar := ifx horizontal then horizontal_rects else vertical_rects;
    strength := scrollbar_strength(*node.bars.*[which], ui.now);

    if !bar.shown || strength <= 0 return;

    hot := node.bars.*[which].hot || node.bars.*[which].dragging;

    if hot array_add(*ui.draw.cmds, faded(Draw_Cmd.{ kind = .RECT, rect = bar.track, color = scrollbar_track_color(strength) }, opacity));

    array_add(*ui.draw.cmds, faded(Draw_Cmd.{ kind = .RECT, rect = bar.thumb, color = scrollbar_color(hot, strength), radius = min(bar.thumb.w, bar.thumb.h) / 2 }, opacity));
}

#scope_export

// Draw borrowed, straight-alpha RGBA8 pixels stretched into `rect`. Keep the pixels alive until
// presentation or readback finishes. Clipping and logical display scaling apply as for rectangles.
// The renderer keeps the picture on the GPU while frames draw it and uploads it again only when
// its pixels or `version` change.
//
// - rect: where to draw, in points.
// - image: the pixels, `.RGBA8`.
// - version: any number that changes whenever the pixels do. Leave it 0 and the renderer compares
//   the pixels itself, which costs a pass over them each frame; a version avoids that.
//
// ```jai
// Raster :: #import "Extensions/Image";
// image := Raster.make_image(2, 2, .RGBA8);
// defer Raster.free(*image);
// ui := headless();
// defer free(*ui);
// draw_image(*ui, .{ 0, 0, 20, 20 }, image);
// ```
draw_image :: (ui: *UI_State, rect: UI_Rect, image: Image, version: u64 = 0) {
    if rect.w <= 0 || rect.h <= 0 || image.width <= 0 || image.height <= 0 return;
    if image.format != .RGBA8 || image.pixels.count != cast(s64) image.width * image.height * 4 return;
    array_add(sink_of(ui), .{ kind = .IMAGE, rect = rect, image = image, version = version, color = .{ 1, 1, 1, 1 }, uv = .{ 0, 0, 1, 1 } });
}

// Draw a texture the app rendered on the UI's GPU, stretched into `rect` and shown opaque. The
// view must stay alive while it is drawn, be a 2D texture with the binding usage, and have a
// filterable float format. `gpu_view` is the widget for this.
//
// - rect: where to draw, in points.
// - view: the texture view.
//
// ```jai
// #import "Extensions/WebGPU";
// ui := headless();
// defer free(*ui);
// fake := cast(WGPUTextureView) 16;
// draw_gpu_view(*ui, .{ 0, 0, 20, 20 }, fake);
// assert(ui.draw.cmds[0].kind == .GPU_VIEW);
// ```
draw_gpu_view :: (ui: *UI_State, rect: UI_Rect, view: WGPUTextureView) {
    if rect.w <= 0 || rect.h <= 0 || !view return;
    array_add(sink_of(ui), .{ kind = .GPU_VIEW, rect = rect, view = view, color = .{ 1, 1, 1, 1 }, uv = .{ 0, 0, 1, 1 } });
}

// How far a line of text in a text node is moved down from the top of its line box so that the middle of its letters,
// halfway between the top of a capital and the top of a lowercase "x", sits on the middle of the box, whatever the
// font's own ascent, descent and line gap are. Centring by the box alone leaves text that looks a little high or low
// next to an icon or a highlight of the same height, and centring on the capitals alone leaves lowercase text low. The one rule for
// every label, tab, menu item, button and row. It is a whole number of device pixels.
//
// ```jai
// ui := headless(.{ system_fonts = true });
// defer free(*ui);
// shift := optical_shift(*ui, .{ size = 14 });
// assert(shift > -3 && shift < 3);
// ```
optical_shift :: (ui: *UI_State, style: Text_Style) -> float {
    metrics := font_metrics(*ui.text, style.font, style.size);
    run := shaped_run(*ui.text, "H", style);

    if !run.glyphs.count || !run.glyphs[0].glyph.visible return 0;

    small := shaped_run(*ui.text, "x", style);

    scale := ui.text.scale;
    capital := run.glyphs[0].glyph.top / scale;
    lower := capital;

    if small.glyphs.count && small.glyphs[0].glyph.visible lower = small.glyphs[0].glyph.top / scale;

    shift := metrics.line_height / 2 + (capital + lower) / 4 - metrics.ascent;

    return round_half_up(shift * scale) / scale;
}

// `text` shortened with a trailing "…" so it fits the room `node` has: its own width, and no further
// than the right edge of its parent. Text that fits comes back unchanged.
fit_text :: (ui: *UI_State, node: *Node, text: string) -> string {
    style := node.style;
    left := node.rect.x + style.padding + style.padding_x;
    right := node.rect.x + node.rect.w - style.padding - style.padding_x;

    // A fragment (a `show` or `each` branch) has no rectangle of its own: the room ends at the container around it.
    parent := layout_parent(node);

    if parent {
        edge := parent.rect.x + parent.rect.w - parent.style.padding - parent.style.padding_x;
        if edge < right right = edge;
    }

    return ellipsize(ui, text, node.text_style, right - left);
}

// `text` shortened with a trailing "…" so it is at most `room` points wide in `style`. Text that fits comes back unchanged.
//
// ```jai
// #import "Extensions/Font";
// ui := headless();
// defer free(*ui);
// style := Text_Style.{ size = 10 };
// assert(ellipsize(*ui, "hello", style, 100) == "hello");
// cut := ellipsize(*ui, "hello world", style, 40);
// assert(cut.count < "hello world".count + 3 && cut != "hello world");
// ```
ellipsize :: (ui: *UI_State, text: string, style: Text_Style, room: float) -> string {
    if text.count == 0 || shaped_width(*ui.text, text, style) <= room + 0.01 return text;

    ellipsis := "…";
    left := room - shaped_width(*ui.text, ellipsis, style);

    if left <= 0 return ellipsis;

    // The longest prefix, cut on a character boundary, that fits. The whole text does not.
    low := 0;
    high := text.count - 1;

    while low < high {
        mid := (low + high + 1) / 2;
        while mid > low && (text[mid] & 0xC0) == 0x80 mid -= 1;

        if mid == low {
            // The middle is inside the character after `low`: try the prefix that ends with it.
            mid += 1;
            while mid <= high && (text[mid] & 0xC0) == 0x80 mid += 1;
            if mid > high break;
        }

        if shaped_width(*ui.text, string.{ mid, text.data }, style) <= left low = mid;
        else high = mid - 1;
    }

    return tprint("%%", string.{ low, text.data }, ellipsis);
}

#scope_module

// The whole device pixel a glyph at device position `x` is placed on, and the quarter pixel past it, as a phase
// for `glyph_at_phase`.
glyph_cell :: (x: float) -> float, int {
    cell := floor(x);
    phase := cast(int) ((x - cell) * SUBPIXEL_PHASES + 0.5);

    if phase >= SUBPIXEL_PHASES return cell + 1, 0;

    return cell, phase;
}

// One glyph of a shaped run whose line starts at `x`. The baseline sits on a whole device pixel, and across the
// glyph goes to the nearest quarter pixel, drawn from the bitmap rasterized for that quarter.
add_glyph :: (ui: *UI_State, x: float, baseline: float, shaped: Shaped_Glyph, color: Color) {
    scale := ui.text.scale;
    px, phase := glyph_cell((x + shaped.x) * scale);
    glyph := glyph_at_phase(*ui.text, shaped.glyph, phase);

    px += glyph.left;
    py := round_half_up((baseline - shaped.y) * scale - glyph.top);
    rect := UI_Rect.{ px / scale, py / scale, glyph.width / scale, glyph.height / scale };

    array_add(sink_of(ui), .{ kind = .GLYPH, rect = rect, color = color, uv = .{ glyph.u0, glyph.v0, glyph.u1, glyph.v1 } });
}
