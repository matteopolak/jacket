// The scrollbar of a view that scrolls itself: where the thumb sits, how it looks, and what a press or a drag on it does.
// A scroll container draws the same thumb (`scroll_thumb`); a widget such as the text editor keeps a `Scrollbar` per axis
// for the state a thumb needs: whether it is held, and how long it stays visible after the view moved.

SCROLLBAR_ZONE :: 12.0; // the strip along the edge that takes presses and hover
SCROLLBAR_THICKNESS :: 4.0;
SCROLLBAR_THICK :: 7.0; // the thumb under the pointer
SCROLLBAR_MARGIN :: 2.0; // between the thumb and the edge
SCROLLBAR_END :: 4.0; // between the thumb's range and the track's ends
SCROLLBAR_MIN_THUMB :: 24.0;
SCROLLBAR_HOLD_SECONDS :: 0.8; // how long the bar stays after the view moved or the pointer left
SCROLLBAR_FADE_SECONDS :: 0.25;

// The state of one scrollbar of a widget.
Scrollbar :: struct {
    until: float64; // drawn at full strength until this time, then fading out
    dragging: bool; // the thumb is held
    grab: float; // where inside the thumb it was taken, along the bar
    hot: bool; // the pointer is over the bar's strip
    seen: float; // the offset the bar last showed, so a move of the view shows the bar again
}

// Where a press on a scrollbar landed.
Scrollbar_Part :: enum u8 {
    NONE;
    THUMB;
    TRACK; // the strip beside the thumb
}

// The strip of a scrollbar and its thumb, in window points.
Scrollbar_Rects :: struct {
    track: UI_Rect;
    thumb: UI_Rect;
    shown: bool; // false when the content fits
}

// The scrollbar of a view that shows `area.h` (or `area.w`) of `content` points, scrolled by `offset`. A vertical bar sits at
// the right edge of `area` and a horizontal one at the bottom; `end_gap` leaves room for the other bar's corner.
//
// ```jai
// bar := scrollbar_rects(.{ 0, 0, 100, 200 }, true, 800, 300);
// assert(bar.shown);
// assert(bar.thumb.h < 200 && bar.thumb.y > 0);
// assert(!scrollbar_rects(.{ 0, 0, 100, 200 }, true, 150, 0).shown);
// ```
scrollbar_rects :: (area: UI_Rect, vertical: bool, content: float, offset: float, thickness: float = SCROLLBAR_THICKNESS, end_gap: float = 0) -> Scrollbar_Rects {
    rects: Scrollbar_Rects;
    view := ifx vertical then area.h else area.w;

    if view <= 0 || content <= view + 0.5 return rects;

    rects.shown = true;

    if vertical rects.track = .{ area.x + area.w - SCROLLBAR_ZONE, area.y, SCROLLBAR_ZONE, max(area.h - end_gap, 0) };
    else rects.track = .{ area.x, area.y + area.h - SCROLLBAR_ZONE, max(area.w - end_gap, 0), SCROLLBAR_ZONE };

    along := max((ifx vertical then rects.track.h else rects.track.w) - 2 * SCROLLBAR_END, 0);
    length := min(max(along * view / content, SCROLLBAR_MIN_THUMB), along);
    start := SCROLLBAR_END + (along - length) * clamp(offset / (content - view), 0, 1);

    if vertical rects.thumb = .{ area.x + area.w - thickness - SCROLLBAR_MARGIN, rects.track.y + start, thickness, length };
    else rects.thumb = .{ rects.track.x + start, area.y + area.h - thickness - SCROLLBAR_MARGIN, length, thickness };

    return rects;
}

// The colour of a thumb: the text colour, faint, and firmer under the pointer. `strength` is 0 to 1.
scrollbar_color :: (hot: bool, strength: float = 1) -> Color {
    color := theme().text;
    color.a *= ifx hot then 0.55 else 0.28;
    color.a *= strength;

    return color;
}

// The colour behind a thumb while the pointer is on its bar.
scrollbar_track_color :: (strength: float) -> Color {
    color := theme().text;
    color.a *= 0.06 * strength;

    return color;
}

// Draws the thumb and, behind it while the pointer is on the bar, its track.
draw_scrollbar :: (ui: *UI_State, rects: Scrollbar_Rects, hot: bool, strength: float) {
    if !rects.shown || strength <= 0 return;

    if hot draw_rect(ui, rects.track, scrollbar_track_color(strength));

    draw_rect(ui, rects.thumb, scrollbar_color(hot, strength), min(rects.thumb.w, rects.thumb.h) / 2);
}

// How visible a bar is at `now`: 1 while it is held, under the pointer or recently used, then fading to 0.
scrollbar_strength :: (bar: *Scrollbar, now: float64) -> float {
    if bar.dragging || bar.hot return 1;
    if bar.until <= 0 return 0; // never shown
    if now < bar.until return 1;

    return clamp(1 - cast(float) ((now - bar.until) / SCROLLBAR_FADE_SECONDS), 0, 1);
}

// Keep the bar visible for the hold time from `now`.
scrollbar_wake :: (bar: *Scrollbar, now: float64) {
    bar.until = max(bar.until, now + SCROLLBAR_HOLD_SECONDS);
}

// The time the bar has fully faded, for a widget to keep drawing until then.
scrollbar_done :: (bar: *Scrollbar) -> float64 {
    return bar.until + SCROLLBAR_FADE_SECONDS;
}

// What a point at (`x`, `y`) is on.
scrollbar_part :: (rects: Scrollbar_Rects, vertical: bool, x: float, y: float) -> Scrollbar_Part {
    if !rects.shown || !contains(rects.track, x, y) return .NONE;

    pointer := ifx vertical then y else x;
    start := ifx vertical then rects.thumb.y else rects.thumb.x;
    length := ifx vertical then rects.thumb.h else rects.thumb.w;

    if pointer >= start && pointer <= start + length return .THUMB;

    return .TRACK;
}

// The offset that puts the thumb's grabbed point under `pointer` (the x or y of the mouse), for a bar over `content` points
// of which `view` show.
scrollbar_offset :: (rects: Scrollbar_Rects, vertical: bool, pointer: float, grab: float, content: float, view: float) -> float {
    track_start := ifx vertical then rects.track.y else rects.track.x;
    length := ifx vertical then rects.thumb.h else rects.thumb.w;
    along := (ifx vertical then rects.track.h else rects.track.w) - 2 * SCROLLBAR_END - length;

    if along <= 0 return 0;

    return clamp((pointer - grab - track_start - SCROLLBAR_END) / along, 0, 1) * (content - view);
}

// A press at (`x`, `y`): the thumb is taken, the strip beside it moves `offset` by one `page` towards the press. Returns
// whether the press was on the bar.
scrollbar_press :: (bar: *Scrollbar, rects: Scrollbar_Rects, vertical: bool, x: float, y: float, content: float, view: float, page: float, offset: *float) -> bool {
    part := scrollbar_part(rects, vertical, x, y);

    if part == .NONE return false;

    pointer := ifx vertical then y else x;
    start := ifx vertical then rects.thumb.y else rects.thumb.x;

    if part == .THUMB {
        bar.dragging = true;
        bar.grab = pointer - start;
    } else {
        direction := ifx pointer < start then -1.0 else 1.0;

        offset.* = clamp(offset.* + direction * page, 0, content - view);
    }

    return true;
}

// The two scrollbars of a view over `area`, the vertical one first. `content_w` or `content_h` of 0 leaves that bar out. The
// bar under the pointer or held is thicker, and the vertical bar leaves the corner free when the horizontal one shows.
//
// ```jai
// bars: [2] Scrollbar;
// vertical, horizontal := scrollbar_pair_rects(*bars, .{ 0, 0, 100, 100 }, 400, 400, 0, 0);
// assert(vertical.shown && horizontal.shown);
// assert(vertical.track.h < 100);
// ```
scrollbar_pair_rects :: (bars: *[2] Scrollbar, area: UI_Rect, content_w: float, content_h: float, offset_x: float, offset_y: float) -> vertical: Scrollbar_Rects, horizontal: Scrollbar_Rects {
    thin_v := scrollbar_rects(area, true, content_h, offset_y);
    thin_h := scrollbar_rects(area, false, content_w, offset_x);
    thick_v := bars.*[0].hot || bars.*[0].dragging;
    thick_h := bars.*[1].hot || bars.*[1].dragging;

    vertical := scrollbar_rects(area, true, content_h, offset_y, ifx thick_v then SCROLLBAR_THICK else SCROLLBAR_THICKNESS, ifx thin_h.shown then SCROLLBAR_ZONE else 0.0);
    horizontal := scrollbar_rects(area, false, content_w, offset_x, ifx thick_h then SCROLLBAR_THICK else SCROLLBAR_THICKNESS, ifx thin_v.shown then SCROLLBAR_ZONE else 0.0);

    return vertical, horizontal;
}

// Moves a held thumb to the pointer at (`x`, `y`). Returns whether a thumb is held.
scrollbar_pair_drag :: (bars: *[2] Scrollbar, vertical: Scrollbar_Rects, horizontal: Scrollbar_Rects, x: float, y: float, area: UI_Rect, content_w: float, content_h: float, now: float64, offset_x: *float, offset_y: *float) -> bool {
    if bars.*[0].dragging {
        offset_y.* = scrollbar_offset(vertical, true, y, bars.*[0].grab, content_h, area.h);
    } else if bars.*[1].dragging {
        offset_x.* = scrollbar_offset(horizontal, false, x, bars.*[1].grab, content_w, area.w);
    } else {
        return false;
    }

    for *bars.* scrollbar_wake(it, now);

    return true;
}

// Whether a bar still needs drawing again as it fades, at `now`.
scrollbar_pair_fading :: (bars: *[2] Scrollbar, now: float64) -> bool {
    for bars.* if now < scrollbar_done(*it) return true;

    return false;
}

// --- Scroll containers: `scroll` and `virtual_list` nodes share the behaviour of the editor's bars. The pointer, the wheel
// and the clock are handled here for every container; each keeps its `Node.bars` state.

// Give a scroll container its scrollbar state. Call once, as the container is made.
make_scrollbars :: (node: *Node) {
    node.bars = scoped_new([2] Scrollbar);

    on_cleanup(node, (node: *Node) {
        ui := node.ui;

        if ui.bar_hot == node ui.bar_hot = null;
        if ui.bar_drag == node ui.bar_drag = null;
        remove_value(*ui.bar_live, node);
    });
}

// The container's two bars, from where it is scrolled. A container scrolls along its axis only, so the other bar is left out.
container_bar_rects :: (node: *Node) -> vertical: Scrollbar_Rects, horizontal: Scrollbar_Rects {
    horizontal := node.axis == .HORIZONTAL;

    return scrollbar_pair_rects(node.bars, node.rect, ifx horizontal then node.content.x else 0.0, ifx horizontal then 0.0 else node.content.y, node.scroll_x, node.scroll_y);
}

// Show the container's bar for the hold time and draw it again as it fades.
wake_scrollbar :: (node: *Node) {
    if !node.bars return;

    ui := node.ui;

    for *node.bars.* scrollbar_wake(it, ui.now);

    if !array_find(ui.bar_live, node) {
        if !ui.bar_live.count ui.bar_due = ui.now + SCROLLBAR_FRAME_SECONDS;
        array_add(*ui.bar_live, node);
    }

    invalidate_paint(node);
}

SCROLLBAR_FRAME_SECONDS :: 0.033;

// Draw each showing or fading bar again, a few times a second, and let go of the ones that have faded.
update_scrollbars :: (ui: *UI_State) {
    if !ui.bar_live.count || ui.now < ui.bar_due return;

    ui.bar_due = ui.now + SCROLLBAR_FRAME_SECONDS;

    for < ui.bar_live {
        invalidate_paint(it);

        if !scrollbar_pair_fading(it.bars, ui.now) remove it;
    }
}

// The scroll container, from `node` outward, whose bar is under the point, and which of its bars it is (0 vertical).
container_bar_at :: (node: *Node, x: float, y: float) -> *Node, int {
    while node {
        if node.scrolls && node.bars {
            vertical, horizontal := container_bar_rects(node);

            if scrollbar_part(vertical, true, x, y) != .NONE return node, 0;
            if scrollbar_part(horizontal, false, x, y) != .NONE return node, 1;
        }

        node = node.parent;
    }

    return null, 0;
}

// The pointer moved with no button held: the bar under it shows firmly, the one it left fades.
hover_scrollbars :: (ui: *UI_State) {
    node, which := container_bar_at(ui.hover, ui.input.mouse_x, ui.input.mouse_y);
    old := ui.bar_hot;

    if node == old && (!node || node.bars.*[which].hot) return;

    if old {
        for *old.bars.* it.hot = false;
        wake_scrollbar(old);
    }

    ui.bar_hot = node;

    if node {
        node.bars.*[which].hot = true;
        wake_scrollbar(node);
    }
}

// A left press on a bar: takes the thumb, or pages the view towards the press. Returns whether the press was on a bar.
press_scrollbar :: (ui: *UI_State) -> bool {
    node, which := container_bar_at(ui.hover, ui.input.mouse_x, ui.input.mouse_y);

    if !node return false;

    vertical, horizontal := container_bar_rects(node);
    line := wheel_line_height(ui, node);
    offset := ifx which == 0 then node.scroll_y else node.scroll_x;
    start := offset;

    if which == 0 scrollbar_press(*node.bars.*[0], vertical, true, ui.input.mouse_x, ui.input.mouse_y, node.content.y, node.rect.h, max(node.rect.h - line, line), *offset);
    else scrollbar_press(*node.bars.*[1], horizontal, false, ui.input.mouse_x, ui.input.mouse_y, node.content.x, node.rect.w, max(node.rect.w - line, line), *offset);

    if node.bars.*[which].dragging ui.bar_drag = node;
    if which == 0 scroll_by(node, 0, offset - start);
    else scroll_by(node, offset - start, 0);

    wake_scrollbar(node);

    return true;
}

// The pointer moved with a thumb held. Returns whether one is.
drag_scrollbar :: (ui: *UI_State) -> bool {
    node := ui.bar_drag;

    if !node return false;

    vertical, horizontal := container_bar_rects(node);
    x := node.scroll_x;
    y := node.scroll_y;

    scrollbar_pair_drag(node.bars, vertical, horizontal, ui.input.mouse_x, ui.input.mouse_y, node.rect, node.content.x, node.content.y, ui.now, *x, *y);
    scroll_by(node, x - node.scroll_x, y - node.scroll_y);
    wake_scrollbar(node);

    return true;
}

// The left button went up: lets go of a held thumb. Returns whether one was held.
release_scrollbar :: (ui: *UI_State) -> bool {
    node := ui.bar_drag;

    if !node return false;

    for *node.bars.* it.dragging = false;

    ui.bar_drag = null;
    wake_scrollbar(node);

    return true;
}
