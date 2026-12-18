// The transform gizmo. It is built as flat shapes in viewport pixels: the same list is drawn over
// the viewport and hit-tested against the pointer, so what can be grabbed is exactly what is drawn.
//
// - Move: three axis arrows, three plane squares (always in the quadrant facing the camera) and a
//   centre square that moves in the view plane.
// - Rotate: three rings (only their half facing the camera), a ring about the view axis, and the
//   inside of the sphere, which tumbles freely.
// - Scale: three axes with cube ends (always in the entity's own space) and a centre cube that
//   scales evenly.
//
// A drag moves every selected entity whose ancestors are not selected too, about one pivot, as one
// undo step. With snapping on (or ctrl held, which flips it) moves, angles and factors go in steps.

// What dragging the gizmo does.
Gizmo_Mode :: enum u8 {
    TRANSLATE;
    ROTATE;
    SCALE;
}

// Whether moving and rotating follow the world axes or the primary selection's own.
Gizmo_Space :: enum u8 {
    WORLD;
    LOCAL;
}

// Where the gizmo sits for a selection of several entities.
Gizmo_Pivot :: enum u8 {
    PIVOT; // at the primary selection's origin
    CENTER; // at the centre of the selection's bounds
}

// A part of the gizmo that can be grabbed. What X, Y and Z do depends on the mode.
Gizmo_Handle :: enum u8 {
    NONE;
    X;
    Y;
    Z;
    YZ; // the plane square across x (its colour is x's)
    XZ;
    XY;
    SCREEN; // move in the view plane
    VIEW_RING; // rotate about the view direction
    TRACKBALL; // rotate freely
    UNIFORM; // scale evenly
}

// The gizmo's settings and the state of a drag.
Gizmo :: struct {
    mode: Gizmo_Mode;
    space: Gizmo_Space;
    pivot_mode: Gizmo_Pivot;
    snap: bool;
    move_step: float = 0.5; @range(0.01,10)
    angle_step: float = 15; @range(1,90) // degrees
    scale_step: float = 0.1; @range(0.01,1)
    visible := true;

    hot: Gizmo_Handle; // under the pointer
    active: Gizmo_Handle; // being dragged

    // The drag, from its start.
    targets: [..] Entity;
    starts: [..] Transform; // world transforms
    pivot: Vec3;
    axes: [3] Vec3;
    start_pointer: Vec2;
    start_point: Vec3; // where the pointer's ray met the handle
    start_param: float; // along the axis
    last_angle: float; // rotate: the angle so far, for unwrapping
    snapping: bool;
    angle: float; // rotate: the angle of the drag so far, radians (for the readout)
    delta: Vec3; // move: the offset so far
    factor: Vec3; // scale: the factors so far

    shapes: [..] Gizmo_Shape;
}

// One drawn piece of the gizmo, in viewport pixels.
Gizmo_Shape_Kind :: enum u8 {
    STROKE; // a polyline `width` pixels wide
    FILL; // a filled convex polygon
    DISC; // a filled circle at points[0] with `radius`
    RING; // a circle outline at points[0] with `radius`, `width` wide
}

GIZMO_MAX_POINTS :: 66;

Gizmo_Shape :: struct {
    kind: Gizmo_Shape_Kind;
    handle: Gizmo_Handle;
    color: Color;
    width: float;
    radius: float;
    points: [GIZMO_MAX_POINTS] Vec2;
    count: s32;
    grab: float; // extra pixels around a stroke that still count as touching it
}

GIZMO_AXIS_COLORS :: Color.[#run rgb(240, 71, 82), #run rgb(133, 214, 61), #run rgb(61, 135, 250)];
GIZMO_HOT :: #run rgb(255, 214, 64);
GIZMO_NEUTRAL :: #run rgb(235, 237, 242);
GIZMO_PIXELS :: 96.0; // the length of an axis on screen, in points

// Frees the gizmo's arrays.
free :: (gizmo: *Gizmo) {
    array_free(gizmo.targets);
    array_free(gizmo.starts);
    array_free(gizmo.shapes);
}

// The unit axis `i` turned by `rotation`.
axis_of :: (rotation: Quat, i: int) -> Vec3 {
    unit := Vec3.{ ifx i == 0 then 1.0 else 0.0, ifx i == 1 then 1.0 else 0.0, ifx i == 2 then 1.0 else 0.0 };
    return rotation * unit;
}

// Where the gizmo sits and how it is turned, or false when nothing selected can move.
gizmo_frame :: (ed: *Editor) -> ok: bool, pivot: Vec3, rotation: Quat {
    primary := selected_entity(ed);
    world := *ed.game.world;

    if !is_valid(primary) || !has(world, primary, Transform) return false, .{}, .{};

    placed := world_transform(world, primary);
    pivot := placed.position;

    if ed.gizmo.pivot_mode == .CENTER {
        roots := selection_roots(ed);
        lo := Vec3.{ FLOAT_MAX, FLOAT_MAX, FLOAT_MAX };
        hi := -lo;

        for roots {
            p := world_position(world, it);
            lo = .{ min(lo.x, p.x), min(lo.y, p.y), min(lo.z, p.z) };
            hi = .{ max(hi.x, p.x), max(hi.y, p.y), max(hi.z, p.z) };
        }

        if roots.count pivot = (lo + hi) * 0.5;
    }

    rotation := Quat.{ 0, 0, 0, 1 };
    if ed.gizmo.space == .LOCAL || ed.gizmo.mode == .SCALE rotation = placed.rotation;

    return true, pivot, rotation;
}

// Pixels per point in the viewport (the window's scale).
viewport_scale :: (ed: *Editor) -> float {
    if ed.ui return ed.ui.text.scale;
    return 1;
}

// --- Shapes ---

add_shape :: (gizmo: *Gizmo, kind: Gizmo_Shape_Kind, handle: Gizmo_Handle, color: Color, width: float = 0) -> *Gizmo_Shape {
    shape := array_add(*gizmo.shapes);
    shape.* = .{};
    shape.kind = kind;
    shape.handle = handle;
    shape.color = color;
    shape.width = width;

    return shape;
}

add_point :: (shape: *Gizmo_Shape, p: Vec2) {
    if shape.count < GIZMO_MAX_POINTS {
        shape.points[shape.count] = p;
        shape.count += 1;
    }
}

// The colour of a handle: its own, gold while hot or dragged, faded while another is dragged.
handle_color :: (gizmo: *Gizmo, handle: Gizmo_Handle, base: Color) -> Color {
    if gizmo.active == handle || (gizmo.active == .NONE && gizmo.hot == handle) return GIZMO_HOT;
    return base;
}

// Fills `ed.gizmo.shapes` with the gizmo as it looks now, in viewport pixels. While a handle is
// dragged only that handle is built.
build_gizmo_shapes :: (ed: *Editor) {
    gizmo := *ed.gizmo;
    gizmo.shapes.count = 0;

    if !gizmo.visible || ed.plugins.active_tool return; // a plugin's tool takes the left button

    ok, pivot, rotation := gizmo_frame(ed);
    if !ok return;

    camera := ed.camera;
    w := ed.viewport.width;
    h := ed.viewport.height;

    center, in_front := world_to_pixel(camera, w, h, pivot);

    if !in_front return;

    k := viewport_scale(ed);
    length_px := GIZMO_PIXELS * k;
    world_length := world_per_pixel(camera, h, pivot) * length_px;
    to_camera := ifx camera.orthographic then -camera_forward(camera) else normalize_or_zero(camera.position - pivot);

    project :: (p: Vec3) -> Vec2 #expand {
        pixel, _ := world_to_pixel(camera, w, h, p);
        return pixel;
    }

    only :: (handle: Gizmo_Handle) -> bool #expand {
        return gizmo.active == .NONE || gizmo.active == handle;
    }

    axes: [3] Vec3;

    for i: 0..2 axes[i] = axis_of(rotation, i);

    if gizmo.mode == .ROTATE {
        // The view ring and the trackball's disc.
        if only(.TRACKBALL) {
            disc := add_shape(gizmo, .DISC, .TRACKBALL, handle_color(gizmo, .TRACKBALL, .{ 1, 1, 1, 0.06 }));
            if gizmo.hot == .TRACKBALL && gizmo.active == .NONE disc.color = .{ 1, 1, 1, 0.12 };
            disc.radius = length_px;
            add_point(disc, center);
        }

        if only(.VIEW_RING) {
            ring := add_shape(gizmo, .RING, .VIEW_RING, handle_color(gizmo, .VIEW_RING, .{ 0.85, 0.87, 0.9, 0.8 }), 2 * k);
            ring.radius = length_px * 1.18;
            ring.grab = 4 * k;
            add_point(ring, center);
        }

        for i: 0..2 {
            handle := cast(Gizmo_Handle) (cast(int) Gizmo_Handle.X + i);
            if !only(handle) continue;

            // The ring's front half: the points on the camera's side of the pivot. A dragged ring
            // is drawn whole.
            u := normalize_or_zero(cross(axes[i], ifx abs(axes[i].y) > 0.9 then Vec3.{ 1, 0, 0 } else Vec3.{ 0, 1, 0 }));
            v := cross(axes[i], u);
            color := handle_color(gizmo, handle, GIZMO_AXIS_COLORS[i]);
            shape: *Gizmo_Shape;

            SEGMENTS :: 64;

            for step: 0..SEGMENTS {
                s, c := dsincos(cast(float) step / SEGMENTS * TAU);
                offset := (u * c + v * s) * world_length;
                facing := dot(normalize_or_zero(offset), to_camera) > -0.02 || gizmo.active == handle;

                if !facing {
                    shape = null;
                    continue;
                }

                if !shape {
                    shape = add_shape(gizmo, .STROKE, handle, color, 2.5 * k);
                    shape.grab = 4 * k;
                }

                add_point(shape, project(pivot + offset));
            }
        }

        return;
    }

    // Plane squares, in the quadrant that faces the camera.
    if gizmo.mode == .TRANSLATE {
        for i: 0..2 {
            handle := cast(Gizmo_Handle) (cast(int) Gizmo_Handle.YZ + i);
            if !only(handle) continue;

            a := axes[(i + 1) % 3];
            b := axes[(i + 2) % 3];

            // Seen edge-on, a square is too thin to grab.
            if abs(dot(axes[i], to_camera)) < 0.2 continue;

            a *= ifx dot(a, to_camera) < 0 then -1.0 else 1.0;
            b *= ifx dot(b, to_camera) < 0 then -1.0 else 1.0;

            near := 0.22 * world_length;
            far := 0.46 * world_length;
            corners := Vec3.[pivot + a * near + b * near, pivot + a * far + b * near, pivot + a * far + b * far, pivot + a * near + b * far];

            base := GIZMO_AXIS_COLORS[i];
            fill := add_shape(gizmo, .FILL, handle, handle_color(gizmo, handle, .{ base.r, base.g, base.b, 0.38 }));

            for corners add_point(fill, project(it));
            if gizmo.hot == handle || gizmo.active == handle fill.color.a = 0.7;

            edge := add_shape(gizmo, .STROKE, .NONE, handle_color(gizmo, handle, base), 1.5 * k);
            for corners add_point(edge, project(it));

            add_point(edge, project(corners[0]));
        }
    }

    // Axes, with an arrow head (move) or a cube (scale).
    for i: 0..2 {
        handle := cast(Gizmo_Handle) (cast(int) Gizmo_Handle.X + i);
        if !only(handle) continue;

        tip := project(pivot + axes[i] * world_length);
        along := tip - center;
        screen_length := length(along);

        // An axis pointing at the camera has nothing to grab.
        if screen_length < length_px * 0.12 continue;

        direction := along / screen_length;
        side := Vec2.{ -direction.y, direction.x };
        color := handle_color(gizmo, handle, GIZMO_AXIS_COLORS[i]);
        start := center + direction * (9 * k);

        stem := add_shape(gizmo, .STROKE, handle, color, 2.5 * k);
        stem.grab = 5 * k;
        add_point(stem, start);

        if gizmo.mode == .TRANSLATE {
            head := 15 * k;

            add_point(stem, tip - direction * (head * 0.5));

            arrow := add_shape(gizmo, .FILL, handle, color);

            add_point(arrow, tip + direction * head);
            add_point(arrow, tip + side * (head * 0.38));
            add_point(arrow, tip - side * (head * 0.38));
        } else {
            add_point(stem, tip);

            half := 6 * k;
            cube := add_shape(gizmo, .FILL, handle, color);

            add_point(cube, tip + direction * half + side * half);
            add_point(cube, tip - direction * half + side * half);
            add_point(cube, tip - direction * half - side * half);
            add_point(cube, tip + direction * half - side * half);
        }
    }

    // The centre handle.
    center_handle := ifx gizmo.mode == .TRANSLATE then Gizmo_Handle.SCREEN else .UNIFORM;
    if only(center_handle) {
        half := 6.5 * k;
        square := add_shape(gizmo, .FILL, center_handle, handle_color(gizmo, center_handle, .{ 0.92, 0.93, 0.95, 0.85 }));

        add_point(square, center + Vec2.{ -half, -half });
        add_point(square, center + Vec2.{ half, -half });
        add_point(square, center + Vec2.{ half, half });
        add_point(square, center + Vec2.{ -half, half });
    }
}

// --- Hit testing ---

// The distance from `p` to the segment from `a` to `b`.
segment_distance :: (p: Vec2, a: Vec2, b: Vec2) -> float {
    ab := b - a;
    t := clamp(dot(p - a, ab) / max(dot(ab, ab), 0.0001), 0, 1);
    return length(p - (a + ab * t));
}

// Whether `p` is inside the convex polygon (either winding).
inside_polygon :: (p: Vec2, points: [] Vec2) -> bool {
    if points.count < 3 return false;

    sign := 0;

    for i: 0..points.count - 1 {
        a := points[i];
        b := points[(i + 1) % points.count];
        c := (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        side := ifx c > 0 then 1 else ifx c < 0 then -1 else 0;

        if side == 0 continue;
        if sign == 0 sign = side;
        else if side != sign return false;
    }

    return true;
}

// Whether a shape touches the pixel.
shape_touches :: (shape: *Gizmo_Shape, p: Vec2) -> bool {
    points := array_view(shape.points, 0, shape.count);

    if shape.kind == {
        case .STROKE;
            reach := shape.width * 0.5 + shape.grab;
            for i: 0..points.count - 2 if segment_distance(p, points[i], points[i + 1]) <= reach return true;
        case .FILL;
            return inside_polygon(p, points);
        case .DISC;
            return length(p - points[0]) <= shape.radius;
        case .RING;
            return abs(length(p - points[0]) - shape.radius) <= shape.width * 0.5 + shape.grab;
    }

    return false;
}

// How eagerly a handle takes the pointer when several touch it: small, precise ones first.
handle_rank :: (handle: Gizmo_Handle) -> int {
    if #complete handle == {
        case .SCREEN; #through;
        case .UNIFORM; return 0;
        case .YZ; #through;
        case .XZ; #through;
        case .XY; return 1;
        case .TRACKBALL; return 4;
        case .VIEW_RING; return 3;
        case .NONE; #through;
        case .X; #through;
        case .Y; #through;
        case .Z; return 2;
    }
}

// The handle under a pixel of the viewport, or NONE.
gizmo_hit_test :: (ed: *Editor, px: float, py: float) -> Gizmo_Handle {
    build_gizmo_shapes(ed);

    best := Gizmo_Handle.NONE;
    best_rank := 1000;
    p := Vec2.{ px, py };

    for *ed.gizmo.shapes {
        if it.handle == .NONE continue;

        rank := handle_rank(it.handle);
        if rank < best_rank && shape_touches(it, p) {
            best = it.handle;
            best_rank = rank;
        }
    }

    return best;
}

// --- Dragging ---

// The closest points of a ray and a line (point `p`, direction `a`): where along each they are.
// Returns false when they are parallel.
closest_on_lines :: (ray: Ray3, p: Vec3, a: Vec3) -> ray_t: float, line_s: float, ok: bool {
    w0 := ray.origin - p;
    b := dot(ray.direction, a);
    c := dot(a, a);
    d := dot(ray.direction, w0);
    e := dot(a, w0);
    denominator := c - b * b; // the ray direction is a unit vector

    if abs(denominator) < 0.000001 return 0, 0, false;

    return (b * e - c * d) / denominator, (e - b * d) / denominator, true;
}

// `value` rounded to a multiple of `step` when snapping.
snapped :: (value: float, step: float, snapping: bool) -> float {
    if !snapping || step <= 0 return value;
    return floor(value / step + 0.5) * step;
}

// The plane a handle drags in, through the pivot: its normal.
drag_plane_normal :: (ed: *Editor, handle: Gizmo_Handle) -> Vec3 {
    gizmo := *ed.gizmo;

    if handle == {
        case .YZ; return gizmo.axes[0];
        case .XZ; return gizmo.axes[1];
        case .XY; return gizmo.axes[2];
        case .X; #through;
        case .Y; #through;
        case .Z;
            if gizmo.mode == .ROTATE return gizmo.axes[cast(int) handle - cast(int) Gizmo_Handle.X];
        case; // the other handles drag in the view plane
    }

    return camera_forward(ed.camera);
}

// Where the ray meets the plane through the pivot with `normal`.
on_plane :: (ray: Ray3, pivot: Vec3, normal: Vec3) -> Vec3, bool {
    hit, ok := raycast(ray, Plane3.{ normal, dot(normal, pivot) });
    if !ok return .{}, false;
    return hit.point, true;
}

// Starts a drag on the handle under the pixel. Returns true when the gizmo took the press.
// `flip_snap` (ctrl held) turns snapping the other way for this drag.
gizmo_begin :: (ed: *Editor, px: float, py: float, flip_snap := false) -> bool {
    gizmo := *ed.gizmo;
    handle := gizmo_hit_test(ed, px, py);

    if handle == .NONE return false;

    ok, pivot, rotation := gizmo_frame(ed);
    if !ok return false;

    gizmo.active = handle;
    gizmo.pivot = pivot;
    for i: 0..2 gizmo.axes[i] = axis_of(rotation, i);

    gizmo.start_pointer = .{ px, py };
    gizmo.snapping = gizmo.snap != flip_snap;
    gizmo.angle = 0;
    gizmo.last_angle = 0;
    gizmo.delta = .{};
    gizmo.factor = .{ 1, 1, 1 };

    gizmo.targets.count = 0;
    gizmo.starts.count = 0;

    for selection_roots(ed) {
        if !has(*ed.game.world, it, Transform) continue;
        array_add(*gizmo.targets, it);
        array_add(*gizmo.starts, world_transform(*ed.game.world, it));
    }

    ray := camera_pixel_ray(ed.camera, ed.viewport.width, ed.viewport.height, px, py);
    axis_index := cast(int) handle - cast(int) Gizmo_Handle.X;

    if (handle == .X || handle == .Y || handle == .Z) && gizmo.mode != .ROTATE {
        _, gizmo.start_param, _ = closest_on_lines(ray, pivot, gizmo.axes[axis_index]);
    } else {
        gizmo.start_point, _ = on_plane(ray, pivot, drag_plane_normal(ed, handle));
    }

    begin_group(ed);
    begin_drag(ed);

    return true;
}

// Moves the dragged entities as the pointer at a pixel says, relative to where the drag began.
gizmo_update :: (ed: *Editor, px: float, py: float) {
    gizmo := *ed.gizmo;
    if gizmo.active == .NONE return;

    handle := gizmo.active;
    pivot := gizmo.pivot;
    ray := camera_pixel_ray(ed.camera, ed.viewport.width, ed.viewport.height, px, py);
    axis_index := cast(int) handle - cast(int) Gizmo_Handle.X;
    on_axis := handle == .X || handle == .Y || handle == .Z;

    if gizmo.mode == {
        case .TRANSLATE;
            delta: Vec3;

            if on_axis {
                _, s, ok := closest_on_lines(ray, pivot, gizmo.axes[axis_index]);
                if !ok return;
                delta = gizmo.axes[axis_index] * snapped(s - gizmo.start_param, gizmo.move_step, gizmo.snapping);
            } else {
                point, ok := on_plane(ray, pivot, drag_plane_normal(ed, handle));
                if !ok return;

                // Snap along the gizmo's own axes.
                raw := point - gizmo.start_point;
                for i: 0..2 delta += gizmo.axes[i] * snapped(dot(raw, gizmo.axes[i]), gizmo.move_step, gizmo.snapping);
            }

            gizmo.delta = delta;

            for gizmo.targets {
                moved := gizmo.starts[it_index];
                moved.position += delta;
                set_world_transform(ed, it, moved);
            }

        case .ROTATE;
            turn: Quat;

            if handle == .TRACKBALL {
                k := ed.camera.sensitivity * 1.6;
                dx := px - gizmo.start_pointer.x;
                dy := py - gizmo.start_pointer.y;
                turn = quat_axis_angle(camera_up(ed.camera), dx * k) * quat_axis_angle(camera_right(ed.camera), dy * k);
            } else {
                axis := drag_plane_normal(ed, handle);
                point, ok := on_plane(ray, pivot, axis);

                if !ok return;

                from := gizmo.start_point - pivot;
                to := point - pivot;
                angle := datan2(dot(cross(from, to), axis), dot(from, to));

                // Unwrap so a drag can go round more than half a turn.
                while angle - gizmo.last_angle > PI angle -= TAU;
                while angle - gizmo.last_angle < -PI angle += TAU;

                gizmo.last_angle = angle;

                step := radians(gizmo.angle_step);

                gizmo.angle = snapped(angle, step, gizmo.snapping);
                turn = quat_axis_angle(axis, gizmo.angle);
            }

            for gizmo.targets {
                start := gizmo.starts[it_index];
                turned := start;
                turned.position = pivot + turn * (start.position - pivot);
                turned.rotation = normalize_or(turn * start.rotation, Quat.IDENTITY);
                set_world_transform(ed, it, turned);
            }

        case .SCALE;
            factor := Vec3.{ 1, 1, 1 };

            if on_axis {
                _, s, ok := closest_on_lines(ray, pivot, gizmo.axes[axis_index]);
                if !ok || abs(gizmo.start_param) < 0.0001 return;
                f := 1 + snapped(s / gizmo.start_param - 1, gizmo.scale_step, gizmo.snapping);
                factor.e[axis_index] = f;
            } else {
                pixels := (px - gizmo.start_pointer.x) - (py - gizmo.start_pointer.y);
                f := 1 + snapped(pixels / (GIZMO_PIXELS * viewport_scale(ed)), gizmo.scale_step, gizmo.snapping);
                factor = .{ f, f, f };
            }

            for i: 0..2 factor.e[i] = max(factor.e[i], 0.001);

            gizmo.factor = factor;

            for gizmo.targets {
                start := gizmo.starts[it_index];
                scaled := start;

                // Each entity grows along its own axes; its offset from the pivot grows along the gizmo's.
                offset := start.position - pivot;
                moved := pivot;

                for i: 0..2 {
                    moved += gizmo.axes[i] * (dot(offset, gizmo.axes[i]) * factor.e[i]);
                    scaled.scale.e[i] = start.scale.e[i] * factor.e[i];
                }

                if gizmo.targets.count > 1 scaled.position = moved;

                set_world_transform(ed, it, scaled);
            }
    }
}

// Ends the drag: everything it did is one undo step.
gizmo_end :: (ed: *Editor) {
    if ed.gizmo.active != .NONE {
        end_drag(ed);
        end_group(ed);
    }

    ed.gizmo.active = .NONE;
}

// Puts the selection back where the drag found it and ends the drag (escape).
gizmo_cancel :: (ed: *Editor) {
    gizmo := *ed.gizmo;
    if gizmo.active == .NONE return;

    for gizmo.targets set_world_transform(ed, it, gizmo.starts[it_index]);
    gizmo_end(ed);
}

// What the drag has done so far, for a readout near the pointer: "", or such as "x 1.50".
gizmo_readout :: (ed: *Editor) -> string {
    gizmo := *ed.gizmo;
    if gizmo.active == .NONE return "";

    if gizmo.mode == {
        case .TRANSLATE;
            d := gizmo.delta;

            return tprint("% %  % %  % %", "x", formatted(d.x), "y", formatted(d.y), "z", formatted(d.z));
        case .ROTATE;
            if gizmo.active == .TRACKBALL return "free";

            return tprint("%°", formatted(gizmo.angle * 180 / PI));
        case .SCALE;
            f := gizmo.factor;

            return tprint("× %  %  %", formatted(f.x), formatted(f.y), formatted(f.z));
    }

    return "";
}

// A number with two decimals for readouts.
formatted :: (value: float) -> string {
    return tprint("%", formatFloat(value, trailing_width = 2, zero_removal = .NO));
}
