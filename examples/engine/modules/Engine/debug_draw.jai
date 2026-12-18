// Immediate debug drawing: lines, boxes, spheres and text that last one frame. Anything may add to
// it during a frame; the renderer draws it on top of the scene and the list is cleared after.

// One line segment with a colour.
Debug_Line :: struct {
    a: Vec3;
    b: Vec3;
    color: Color;
}

// A text label in world space.
Debug_Text :: struct {
    position: Vec3;
    text: string;
    color: Color;
}

// This frame's debug shapes.
Debug_Draw :: struct {
    lines: [..] Debug_Line;
    texts: [..] Debug_Text;
    depth_test := true;
    enabled := true;
}

// A line from `a` to `b`.
//
// ```jai
// d: Debug_Draw;
// defer free(*d);
// line(*d, Vec3.{ 0, 0, 0 }, Vec3.{ 1, 1, 1 }, .{ 1, 0, 0, 1 });
// box(*d, Aabb3.{ Vec3.{ -1, -1, -1 }, Vec3.{ 1, 1, 1 } }, .{ 0, 1, 0, 1 });
// assert(d.lines.count == 13);
// ```
line :: (d: *Debug_Draw, a: Vec3, b: Vec3, color := Color.{ 1, 1, 1, 1 }) {
    if !d.enabled return;
    array_add(*d.lines, .{ a, b, color });
}

// The twelve edges of a box.
box :: (d: *Debug_Draw, b: Aabb3, color := Color.{ 1, 1, 1, 1 }) {
    c: [8] Vec3;

    for i: 0..7 {
        c[i] = .{
            ifx i & 1 then b.max.x else b.min.x,
            ifx i & 2 then b.max.y else b.min.y,
            ifx i & 4 then b.max.z else b.min.z,
        };
    }

    edges :: int.[0, 1, 1, 3, 3, 2, 2, 0, 4, 5, 5, 7, 7, 6, 6, 4, 0, 4, 1, 5, 2, 6, 3, 7];
    i := 0;

    while i < edges.count {
        line(d, c[edges[i]], c[edges[i + 1]], color);
        i += 2;
    }
}

// A box turned and placed by a transform (its size is `half * 2` before scaling).
oriented_box :: (d: *Debug_Draw, t: Transform, half: Vec3, color := Color.{ 1, 1, 1, 1 }) {
    c: [8] Vec3;

    for i: 0..7 {
        local := Vec3.{
            ifx i & 1 then half.x else -half.x,
            ifx i & 2 then half.y else -half.y,
            ifx i & 4 then half.z else -half.z,
        };

        c[i] = transform_point(t, local);
    }

    edges :: int.[0, 1, 1, 3, 3, 2, 2, 0, 4, 5, 5, 7, 7, 6, 6, 4, 0, 4, 1, 5, 2, 6, 3, 7];
    i := 0;

    while i < edges.count {
        line(d, c[edges[i]], c[edges[i + 1]], color);
        i += 2;
    }
}

// Three circles around a center.
sphere :: (d: *Debug_Draw, center: Vec3, radius: float, color := Color.{ 1, 1, 1, 1 }, segments := 24) {
    for axis: 0..2 {
        previous: Vec3;

        for i: 0..segments {
            s, c := dsincos(cast(float) i / segments * TAU);
            p: Vec3;

            if axis == 0 p = .{ c, s, 0 };
            else if axis == 1 p = .{ 0, c, s };
            else p = .{ s, 0, c };

            p = center + p * radius;

            if i > 0 line(d, previous, p, color);

            previous = p;
        }
    }
}

// An arrow from `from` to `to`.
arrow :: (d: *Debug_Draw, from: Vec3, to: Vec3, color := Color.{ 1, 1, 1, 1 }) {
    line(d, from, to, color);

    dir := to - from;
    l := length(dir);

    if l < 0.0001 return;

    dir /= l;
    side := cross(dir, ifx abs(dir.y) < 0.9 then Vec3.{ 0, 1, 0 } else Vec3.{ 1, 0, 0 });
    side = normalize_or_zero(side) * l * 0.08;
    back := to - dir * l * 0.15;

    line(d, to, back + side, color);
    line(d, to, back - side, color);
}

// A grid on the xz plane, `cells` each way, `step` apart.
grid :: (d: *Debug_Draw, cells: s32 = 20, step: float = 1, color := Color.{ 0.5, 0.5, 0.55, 0.35 }) {
    half := cells * step * 0.5;

    for i: 0..cells {
        x := -half + i * step;
        c := color;

        if i * 2 == cells c.w = min(color.w * 2, 1);

        line(d, .{ x, 0, -half }, .{ x, 0, half }, c);
        line(d, .{ -half, 0, x }, .{ half, 0, x }, c);
    }
}

// The three axes of a transform: x red, y green, z blue.
axes :: (d: *Debug_Draw, t: Transform, size: float = 1) {
    arrow(d, t.position, t.position + right(t) * size, .{ 0.95, 0.3, 0.3, 1 });
    arrow(d, t.position, t.position + up(t) * size, .{ 0.4, 0.9, 0.4, 1 });
    arrow(d, t.position, t.position - forward(t) * size, .{ 0.35, 0.55, 1, 1 });
}

// A text label at a point.
text :: (d: *Debug_Draw, position: Vec3, message: string, color := Color.{ 1, 1, 1, 1 }) {
    if !d.enabled return;
    array_add(*d.texts, .{ position, copy_string(message,, temp), color });
}

// Forgets this frame's shapes.
clear :: (d: *Debug_Draw) {
    d.lines.count = 0;
    d.texts.count = 0;
}

// Releases the lists.
free :: (d: *Debug_Draw) {
    array_free(d.lines);
    array_free(d.texts);
}
