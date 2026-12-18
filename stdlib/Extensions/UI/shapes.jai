// Vector shapes for custom paint procedures: thick lines, polylines, polygons, circles, ellipses
// and arcs. All are anti-aliased by the renderer, take points (like `draw_rect`) and are clipped
// like everything else. Shapes with a translucent colour that overlap themselves (the joints of
// a polyline) blend twice there; draw those with an opaque colour.

// Fill `rect` with a gradient from `from` to `to`.
//
// - ui: the UI whose display list gets the entry.
// - rect: the area to fill, in points.
// - from: the colour at the start of the gradient.
// - to: the colour at its end.
// - angle: the direction in radians: 0 runs from the top edge to the bottom edge, π/2 from the right edge to the left.
// - radius: corner radius in points.
// - border: outline width in points, drawn inside.
// - border_color: outline colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_rect_gradient(*ui, .{ 0, 0, 80, 24 }, rgb(70, 74, 82), rgb(50, 53, 60), radius = 6);
// assert(ui.draw.cmds[0].kind == .GRADIENT);
// ```
draw_rect_gradient :: (ui: *UI_State, rect: UI_Rect, from: Color, to: Color, angle: float = 0, radius: float = 0, border: float = 0, border_color: Color = .{}) {
    if rect.w <= 0 || rect.h <= 0 return;

    array_add(sink_of(ui), .{ kind = .GRADIENT, rect = pixel_rect(ui, rect), color = from, color2 = to, border_color = border_color, radius = radius, border = border, uv = .{ angle, 0, 0, 0 } });
}

// Draw a soft shadow of a rounded rectangle: it fades from the rectangle's edge outwards over
// `blur` points. Draw it before the rectangle it belongs to.
//
// - ui: the UI whose display list gets the entry.
// - rect: the rectangle that casts it, in points.
// - radius: that rectangle's corner radius.
// - blur: how far the shadow fades, in points.
// - color: the shadow colour; its alpha is the strength at the edge.
// - offset_x: how far the shadow is moved right.
// - offset_y: how far it is moved down.
// - spread: how much the shadow's shape is grown (or shrunk, when negative) before it blurs.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_shadow(*ui, .{ 20, 20, 100, 60 }, 8, 16, rgb(0, 0, 0, 120), offset_y = 6);
// assert(ui.draw.cmds[0].kind == .SHADOW);
// ```
draw_shadow :: (ui: *UI_State, rect: UI_Rect, radius: float, blur: float, color: Color, offset_x: float = 0, offset_y: float = 0, spread: float = 0) {
    if color.a <= 0 || blur <= 0 || rect.w <= 0 || rect.h <= 0 return;

    shape := UI_Rect.{ rect.x + offset_x - spread, rect.y + offset_y - spread, rect.w + 2 * spread, rect.h + 2 * spread };
    reach := blur + 1;
    area := UI_Rect.{ shape.x - reach, shape.y - reach, shape.w + 2 * reach, shape.h + 2 * reach };

    array_add(sink_of(ui), .{ kind = .SHADOW, rect = area, color = color, radius = max(radius + spread, 0), border = blur, uv = .{ shape.x, shape.y, shape.w, shape.h } });
}

// Draw a straight line of `width` points with round ends.
//
// - ui: the UI whose display list gets the entry.
// - a: where the line starts, in points.
// - b: where it ends.
// - width: the thickness in points.
// - color: the colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_line(*ui, .{ 10, 10 }, .{ 60, 40 }, 2, rgb(255, 255, 255));
// assert(ui.draw.cmds[0].kind == .LINE);
// ```
draw_line :: (ui: *UI_State, a: Vec2, b: Vec2, width: float, color: Color) {
    if width <= 0 || color.a <= 0 return;

    pad := width / 2 + 1;
    x0 := min(a.x, b.x) - pad;
    y0 := min(a.y, b.y) - pad;
    x1 := max(a.x, b.x) + pad;
    y1 := max(a.y, b.y) + pad;

    array_add(sink_of(ui), .{ kind = .LINE, rect = .{ x0, y0, x1 - x0, y1 - y0 }, color = color, radius = width / 2, uv = .{ a.x, a.y, b.x, b.y } });
}

// Draw connected lines through `points`, each `width` points thick, with round joints.
//
// - ui: the UI whose display list gets the entries.
// - points: the corners, in points. Fewer than two draw nothing.
// - width: the thickness in points.
// - color: the colour.
// - closed: also join the last point to the first.
//
// ```jai
// #import "Extensions/Linear";
// ui := headless();
// defer free(*ui);
// corners: [3] Vec2 = .[.{ 0, 0 }, .{ 20, 0 }, .{ 20, 20 }];
// draw_polyline(*ui, corners, 2, rgb(255, 255, 255), closed = true);
// assert(ui.draw.cmds.count == 3);
// ```
draw_polyline :: (ui: *UI_State, points: [] Vec2, width: float, color: Color, closed: bool = false) {
    if points.count < 2 return;

    for 1..points.count - 1 draw_line(ui, points[it - 1], points[it], width, color);

    if closed && points.count > 2 draw_line(ui, points[points.count - 1], points[0], width, color);
}

// Fill a triangle.
//
// - ui: the UI whose display list gets the entries.
// - a: the first corner, in points.
// - b: the second corner.
// - c: the third corner.
// - color: the fill colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_triangle(*ui, .{ 0, 0 }, .{ 10, 0 }, .{ 0, 10 }, rgb(255, 0, 0));
// assert(ui.draw.cmds[0].kind == .POLYGON);
// ```
draw_triangle :: (ui: *UI_State, a: Vec2, b: Vec2, c: Vec2, color: Color) {
    corners: [3] Vec2 = .[a, b, c];
    draw_polygon(ui, corners, color);
}

// Fill a convex polygon in one piece, so a translucent fill has no seams.
//
// - ui: the UI whose display list gets the entries.
// - points: the corners in order, clockwise or not. Fewer than three, or all on a line, draw
//   nothing. A concave polygon draws wrongly.
// - color: the fill colour.
//
// ```jai
// #import "Extensions/Linear";
// ui := headless();
// defer free(*ui);
// quad: [4] Vec2 = .[.{ 0, 0 }, .{ 10, 0 }, .{ 10, 10 }, .{ 0, 10 }];
// draw_polygon(*ui, quad, rgb(0, 255, 0, 128));
// assert(ui.draw.cmds[0].kind == .POLYGON && ui.draw.cmds[1].kind == .POLYGON_DATA);
// ```
draw_polygon :: (ui: *UI_State, points: [] Vec2, color: Color) {
    count := points.count;

    if count < 3 || color.a <= 0 return;

    area := 0.0;
    x0 := points[0].x;
    y0 := points[0].y;
    x1 := x0;
    y1 := y0;

    for points {
        next := points[(it_index + 1) % count];

        area += it.x * next.y - next.x * it.y;
        x0 = min(x0, it.x);
        y0 = min(y0, it.y);
        x1 = max(x1, it.x);
        y1 = max(y1, it.y);
    }

    if area == 0 return;

    // The renderer wants one winding: the one with a positive sum.
    reversed := area < 0;

    array_add(sink_of(ui), .{ kind = .POLYGON, rect = .{ x0 - 1, y0 - 1, x1 - x0 + 2, y1 - y0 + 2 }, color = color, radius = cast(float) count });

    index := 0;

    while index < count {
        cmd := Draw_Cmd.{ kind = .POLYGON_DATA };
        packed: [8] Vec2;
        last: Vec2;

        for slot: 0..7 {
            if index + slot < count {
                source := ifx reversed then count - 1 - (index + slot) else index + slot;
                last = points[source];
            }

            packed[slot] = last;
        }

        cmd.rect = .{ packed[0].x, packed[0].y, packed[1].x, packed[1].y };
        cmd.uv = .{ packed[2].x, packed[2].y, packed[3].x, packed[3].y };
        cmd.color = .{ packed[4].x, packed[4].y, packed[5].x, packed[5].y };
        cmd.border_color = .{ packed[6].x, packed[6].y, packed[7].x, packed[7].y };

        array_add(sink_of(ui), cmd);
        index += 8;
    }
}

// Fill a circle.
//
// - ui: the UI whose display list gets the entry.
// - center: the middle, in points.
// - radius: the radius in points.
// - color: the fill colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_circle(*ui, .{ 20, 20 }, 8, rgb(255, 255, 0));
// assert(ui.draw.cmds[0].radius == 8);
// ```
draw_circle :: (ui: *UI_State, center: Vec2, radius: float, color: Color) {
    draw_rect(ui, .{ center.x - radius, center.y - radius, 2 * radius, 2 * radius }, color, radius);
}

// Outline a circle: the line is `width` points thick and lies inside `radius`.
//
// - ui: the UI whose display list gets the entry.
// - center: the middle, in points.
// - radius: the outer radius in points.
// - width: the thickness in points.
// - color: the line colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_circle_outline(*ui, .{ 20, 20 }, 8, 2, rgb(255, 255, 0));
// assert(ui.draw.cmds[0].border == 2);
// ```
draw_circle_outline :: (ui: *UI_State, center: Vec2, radius: float, width: float, color: Color) {
    draw_rect(ui, .{ center.x - radius, center.y - radius, 2 * radius, 2 * radius }, .{}, radius, width, color);
}

// Fill an ellipse, or outline it when `outline` is above zero (the line lies inside the radii).
//
// - ui: the UI whose display list gets the entry.
// - center: the middle, in points.
// - radius_x: the horizontal radius.
// - radius_y: the vertical radius.
// - color: the colour.
// - outline: the line thickness; 0 fills the ellipse.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_ellipse(*ui, .{ 30, 20 }, 20, 10, rgb(0, 255, 255));
// assert(ui.draw.cmds[0].kind == .ELLIPSE);
// ```
draw_ellipse :: (ui: *UI_State, center: Vec2, radius_x: float, radius_y: float, color: Color, outline: float = 0) {
    if radius_x <= 0 || radius_y <= 0 || color.a <= 0 return;

    rect := UI_Rect.{ center.x - radius_x - 1, center.y - radius_y - 1, 2 * radius_x + 2, 2 * radius_y + 2 };

    array_add(sink_of(ui), .{ kind = .ELLIPSE, rect = rect, color = color, border = outline, uv = .{ center.x, center.y, radius_x, radius_y } });
}

// Stroke part of a circle, with round ends. `width` is centred on `radius`.
//
// - ui: the UI whose display list gets the entry.
// - center: the middle, in points.
// - radius: the radius of the line's centre, in points.
// - start: where the arc begins, in radians. 0 points right and angles grow clockwise on screen.
// - sweep: how far it goes, in radians; 2π or more is a whole circle.
// - width: the thickness in points.
// - color: the colour.
//
// ```jai
// #import "Extensions/Linear";
// ui := headless();
// defer free(*ui);
// draw_arc(*ui, .{ 30, 30 }, 20, 0, PI, 2, rgb(255, 255, 255));
// assert(ui.draw.cmds[0].kind == .ARC);
// ```
draw_arc :: (ui: *UI_State, center: Vec2, radius: float, start: float, sweep: float, width: float, color: Color) {
    if radius <= 0 || width <= 0 || sweep <= 0 || color.a <= 0 return;

    reach := radius + width / 2 + 1;

    array_add(sink_of(ui), .{ kind = .ARC, rect = .{ center.x - reach, center.y - reach, 2 * reach, 2 * reach }, color = color, radius = start, border = sweep, uv = .{ center.x, center.y, radius, width / 2 } });
}
