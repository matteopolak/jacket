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

// Draws the thumb and, behind it while the pointer is on the bar, its track.
draw_scrollbar :: (ui: *UI_State, rects: Scrollbar_Rects, hot: bool, strength: float) {
    if !rects.shown || strength <= 0 return;

    if hot {
        color := theme().text;
        color.a *= 0.06 * strength;
        draw_rect(ui, rects.track, color);
    }

    draw_rect(ui, rects.thumb, scrollbar_color(hot, strength), min(rects.thumb.w, rects.thumb.h) / 2);
}

// How visible a bar is at `now`: 1 while it is held, under the pointer or recently used, then fading to 0.
scrollbar_strength :: (bar: *Scrollbar, now: float64) -> float {
    if bar.dragging || bar.hot return 1;
    if now <= bar.until return 1;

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
