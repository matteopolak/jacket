// The viewport's own camera, rays through its pixels and picking. Nothing here needs a GPU.

// The viewport's camera. Right-drag looks and WASD flies; alt-drag orbits around the pivot (a point
// `distance` in front), middle-drag pans, the wheel dollies toward the pivot. Framing and view
// snaps glide there over a short animation.
Fly_Camera :: struct {
    position: Vec3 = .{ 6, 5, 9 };
    yaw: float = 0.55; // radians about +y; 0 looks down -z
    pitch: float = -0.35; // radians about x; negative looks down
    distance: float = 10; @range(0.1,1000) // how far in front the orbit pivot is
    orthographic: bool;
    ortho_size: float = 6; @range(0.1,1000) // half the visible height when orthographic
    fov: float = 60; @range(20,120)
    near: float = 0.1;
    speed: float = 6; @range(0.5,60) // metres per second
    boost: float = 3; @range(1,10) // speed factor while shift is held
    sensitivity: float = 0.0035; @range(0.0005,0.02) // radians per pixel

    // A glide in progress (`glide` > 0): from where the camera was to where it is going.
    glide: float; // the part left, 1 to 0
    from: Camera_Pose;
    to: Camera_Pose;
}

// Where a camera is and looks: what a glide moves between.
Camera_Pose :: struct {
    pivot: Vec3;
    yaw: float;
    pitch: float;
    distance: float;
    ortho_size: float;
}

PITCH_LIMIT :: 1.5703;

// What the camera looks along: its orientation as a quaternion.
camera_rotation :: (c: Fly_Camera) -> Quat {
    return quat_euler(c.pitch, c.yaw, 0);
}

// The direction the camera looks.
camera_forward :: (c: Fly_Camera) -> Vec3 {
    return camera_rotation(c) * .{ 0, 0, -1 };
}

// The camera's right direction.
camera_right :: (c: Fly_Camera) -> Vec3 {
    return camera_rotation(c) * .{ 1, 0, 0 };
}

// The camera's up direction.
camera_up :: (c: Fly_Camera) -> Vec3 {
    return camera_rotation(c) * .{ 0, 1, 0 };
}

// The point the camera orbits around and dollies toward.
camera_pivot :: (c: Fly_Camera) -> Vec3 {
    return c.position + camera_forward(c) * c.distance;
}

// The camera's pose, for glides.
camera_pose :: (c: Fly_Camera) -> Camera_Pose {
    return .{ camera_pivot(c), c.yaw, c.pitch, c.distance, c.ortho_size };
}

// Puts the camera at a pose at once.
set_pose :: (c: *Fly_Camera, pose: Camera_Pose) {
    c.yaw = pose.yaw;
    c.pitch = clamp(pose.pitch, -PITCH_LIMIT, PITCH_LIMIT);
    c.distance = max(pose.distance, 0.05);
    c.ortho_size = max(pose.ortho_size, 0.05);
    c.position = pose.pivot - camera_forward(c) * c.distance;
}

// Starts a glide to `pose` (or jumps there when `instant`). Yaw takes the short way round.
glide_to :: (c: *Fly_Camera, pose: Camera_Pose, instant := false) {
    if instant {
        c.glide = 0;
        set_pose(c, pose);
        return;
    }

    c.from = camera_pose(c);
    c.to = pose;

    turn := c.to.yaw - c.from.yaw;
    while turn > PI turn -= TAU;
    while turn < -PI turn += TAU;

    c.to.yaw = c.from.yaw + turn;

    c.glide = 1;
}

GLIDE_SECONDS :: 0.25;

// Advances a glide by `dt` seconds. Returns whether the camera moved.
camera_tick :: (c: *Fly_Camera, dt: float) -> bool {
    if c.glide <= 0 return false;

    c.glide = max(c.glide - dt / GLIDE_SECONDS, 0);
    k := Ease.smoothstep(1 - c.glide);

    pose: Camera_Pose;
    pose.pivot = mix(c.from.pivot, c.to.pivot, k);
    pose.yaw = mix(c.from.yaw, c.to.yaw, k);
    pose.pitch = mix(c.from.pitch, c.to.pitch, k);
    pose.distance = mix(c.from.distance, c.to.distance, k);
    pose.ortho_size = mix(c.from.ortho_size, c.to.ortho_size, k);
    set_pose(c, pose);

    return true;
}

// Turns the camera in place by a pointer movement in pixels; the pitch stops short of straight up and down.
fly_look :: (c: *Fly_Camera, dx: float, dy: float) {
    c.glide = 0;
    c.yaw -= dx * c.sensitivity;
    c.pitch = clamp(c.pitch - dy * c.sensitivity, -PITCH_LIMIT, PITCH_LIMIT);
}

// Turns the camera around its pivot by a pointer movement in pixels.
orbit :: (c: *Fly_Camera, dx: float, dy: float) {
    pose := camera_pose(c);
    pose.yaw -= dx * c.sensitivity * 1.4;
    pose.pitch -= dy * c.sensitivity * 1.4;
    c.glide = 0;
    set_pose(c, pose);
}

// How many world units one pixel covers at `p`, for a viewport `height` pixels tall.
world_per_pixel :: (c: Fly_Camera, height: int, p: Vec3) -> float {
    h := max(cast(float) height, 1);
    if c.orthographic return c.ortho_size * 2 / h;

    depth := max(dot(p - c.position, camera_forward(c)), c.near);
    return depth * 2 * tan(radians(c.fov) * 0.5) / h;
}

// Slides the camera and its pivot sideways so the pivot follows the pointer.
pan :: (c: *Fly_Camera, dx: float, dy: float, height: int) {
    scale := world_per_pixel(c, height, camera_pivot(c));
    c.glide = 0;
    c.position += camera_right(c) * (-dx * scale) + camera_up(c) * (dy * scale);
}

// Moves toward the pivot (positive `steps`) or away from it; in orthographic views it zooms.
dolly :: (c: *Fly_Camera, steps: float) {
    factor := pow(0.85, steps);
    pose := camera_pose(c);

    if c.orthographic pose.ortho_size *= factor;
    else pose.distance *= factor;

    c.glide = 0;
    set_pose(c, pose);
}

// Moves the camera for `dt` seconds. `move` is the wanted direction in the camera's own terms:
// x right, y up (along the world), z forward. `fast` multiplies the speed by `boost`.
fly_move :: (c: *Fly_Camera, move: Vec3, dt: float, fast := false) {
    right := camera_right(c);
    forward := camera_forward(c);

    direction := right * move.x + Vec3.{ 0, 1, 0 } * move.y + forward * move.z;
    speed := c.speed * ifx fast then c.boost else 1.0;

    c.glide = 0;
    c.position += direction * speed * dt;
}

// Glides so a sphere at `center` with `radius` fills the view, looking along the current direction.
focus_camera :: (c: *Fly_Camera, center: Vec3, radius: float, instant := false) {
    r := max(radius, 0.1);
    pose := camera_pose(c);
    pose.pivot = center;
    pose.distance = max(r / sin(radians(c.fov) * 0.5) * 1.15, c.near * 4);
    pose.ortho_size = r * 1.2;
    glide_to(c, pose, instant);
}

// A view along a world axis.
View_Direction :: enum u8 {
    RIGHT; // from +x
    LEFT; // from -x
    TOP; // from +y
    BOTTOM; // from -y
    FRONT; // from +z
    BACK; // from -z
}

// Glides to look along a world axis at the current pivot.
snap_view :: (c: *Fly_Camera, direction: View_Direction, instant := false) {
    pose := camera_pose(c);

    if direction == {
        case .RIGHT;
            pose.yaw = PI * 0.5;
            pose.pitch = 0;
        case .LEFT;
            pose.yaw = -PI * 0.5;
            pose.pitch = 0;
        case .TOP;
            pose.yaw = 0;
            pose.pitch = -PITCH_LIMIT;
        case .BOTTOM;
            pose.yaw = 0;
            pose.pitch = PITCH_LIMIT;
        case .FRONT;
            pose.yaw = 0;
            pose.pitch = 0;
        case .BACK;
            pose.yaw = PI;
            pose.pitch = 0;
    }

    glide_to(c, pose, instant);
}

// Switches between perspective and an orthographic view of about the same size at the pivot.
toggle_orthographic :: (c: *Fly_Camera) {
    if !c.orthographic c.ortho_size = c.distance * tan(radians(c.fov) * 0.5);
    else c.distance = c.ortho_size / tan(radians(c.fov) * 0.5);

    c.orthographic = !c.orthographic;
    c.glide = 0;
}

// How far behind its position an orthographic camera really is, so nothing near the pivot is
// behind it.
ORTHO_PULLBACK :: 500.0;

// The camera as the renderer takes it.
camera_render_view :: (c: Fly_Camera) -> Render_View {
    view: Render_View;
    view.position = c.position;
    view.rotation = camera_rotation(c);
    view.fov = c.fov;
    view.near = c.near;

    if c.orthographic {
        view.projection = .ORTHOGRAPHIC;
        view.ortho_size = c.ortho_size;
        view.position = c.position - camera_forward(c) * ORTHO_PULLBACK;
    }

    return view;
}

// Whether two cameras show the same picture and neither is on its way elsewhere.
same_view :: (a: Fly_Camera, b: Fly_Camera) -> bool {
    if a.glide > 0 || b.glide > 0 || a.orthographic != b.orthographic return false;

    return a.position == b.position && a.yaw == b.yaw && a.pitch == b.pitch && a.ortho_size == b.ortho_size && a.fov == b.fov;
}

// Puts the camera where `view` looks from, with its lens. A roll is dropped: this camera has none.
//
// ```jai
// camera: Fly_Camera;
// look_through(*camera, .{ position = .{ 1, 2, 3 }, rotation = quat_euler(-0.5, 2, 0) });
// assert(camera.position == .{ 1, 2, 3 });
// assert(abs(camera.pitch + 0.5) < 0.001 && abs(camera.yaw - 2) < 0.001);
// ```
look_through :: (c: *Fly_Camera, view: Render_View) {
    forward := view.rotation * Vec3.{ 0, 0, -1 };
    right := view.rotation * Vec3.{ 1, 0, 0 };
    level := length(Vec2.{ forward.x, forward.z });

    c.glide = 0;
    c.position = view.position;
    c.pitch = atan2(forward.y, level);
    // Straight up or down, only the right side still tells the heading.
    c.yaw = ifx level > 0.001 then atan2(-forward.x, -forward.z) else atan2(-right.z, right.x);
    c.orthographic = view.projection == .ORTHOGRAPHIC;
    c.ortho_size = view.ortho_size;
    c.fov = view.fov;
    c.near = view.near;
}

// The ray through a pixel of the viewport (pixel 0, 0 is the top left).
//
// ```jai
// ray := camera_pixel_ray(.{}, 200, 100, 100, 50);
// assert(dot(ray.direction, camera_forward(.{})) > 0.999);
// ```
camera_pixel_ray :: (c: Fly_Camera, width: int, height: int, px: float, py: float) -> Ray3 {
    w := max(cast(float) width, 1);
    h := max(cast(float) height, 1);

    ndc_x := (px + 0.5) / w * 2 - 1;
    ndc_y := 1 - (py + 0.5) / h * 2;
    aspect := w / h;
    rotation := camera_rotation(c);

    ray: Ray3;

    if c.orthographic {
        offset := Vec3.{ ndc_x * aspect * c.ortho_size, ndc_y * c.ortho_size, 0 };
        ray.direction = camera_forward(c);
        ray.origin = c.position + rotation * offset - ray.direction * ORTHO_PULLBACK;
        return ray;
    }

    half := tan(radians(c.fov) * 0.5);
    local := normalize(Vec3.{ ndc_x * aspect * half, ndc_y * half, -1 });

    ray.origin = c.position;
    ray.direction = normalize_or_zero(rotation * local);

    return ray;
}

// Where a world point lands in the viewport, in pixels, and whether it is in front of the camera.
world_to_pixel :: (c: Fly_Camera, width: int, height: int, p: Vec3) -> Vec2, bool {
    local := conjugate(camera_rotation(c)) * (p - c.position);

    w := max(cast(float) width, 1);
    h := max(cast(float) height, 1);
    aspect := w / h;

    ndc_x, ndc_y: float;

    if c.orthographic {
        if local.z > ORTHO_PULLBACK return .{}, false;
        ndc_x = local.x / (c.ortho_size * aspect);
        ndc_y = local.y / c.ortho_size;
    } else {
        if local.z > -0.0001 return .{}, false;
        half := tan(radians(c.fov) * 0.5);
        ndc_x = local.x / (-local.z * half * aspect);
        ndc_y = local.y / (-local.z * half);
    }

    return .{ (ndc_x * 0.5 + 0.5) * w - 0.5, (0.5 - ndc_y * 0.5) * h - 0.5 }, true;
}

// --- Picking ---

// Component-wise division.
divide3 :: (a: Vec3, b: Vec3) -> Vec3 {
    return .{ a.x / b.x, a.y / b.y, a.z / b.z };
}

// A point in a transform's local space.
to_local_point :: (t: Transform, p: Vec3) -> Vec3 {
    return divide3(conjugate(t.rotation) * (p - t.position), t.scale);
}

// A direction in a transform's local space (not normalised: ray parameters stay comparable).
to_local_direction :: (t: Transform, d: Vec3) -> Vec3 {
    return divide3(conjugate(t.rotation) * d, t.scale);
}

// The box an entity is picked by, in its own space: its mesh's bounds, or a small box for things
// with no mesh (lights, cameras, empties) so they can be clicked too.
pick_bounds :: (game: *Game, e: Entity) -> Aabb3 {
    renderer := get(*game.world, e, Mesh_Renderer);

    if renderer {
        mesh := get(*game.assets.meshes, renderer.mesh);
        if mesh && !is_empty(mesh.bounds) return mesh.bounds;
    }

    half: float = ifx has(*game.world, e, Light) || has(*game.world, e, Camera) then 0.4 else 0.25;

    return from_center_half_extents(Aabb3, .{}, .{ half, half, half });
}

// The nearest entity the ray hits (its pick box), the distance, or NO_ENTITY. Entities marked
// `Editor_Only` are skipped.
pick_entity :: (game: *Game, ray: Ray3, max_t: float = 10000) -> Entity, float {
    world := *game.world;
    best := NO_ENTITY;
    best_t := max_t;

    for view: query(world, .[Transform, World_Matrix], .[Editor_Only]) {
        matrices := column(view, World_Matrix);
        list := entities(view);

        for matrix, i: matrices {
            t := matrix.transform;
            local := Ray3.{ to_local_point(t, ray.origin), to_local_direction(t, ray.direction) };

            hit, ok := raycast(local, pick_bounds(game, list[i]), best_t);

            if ok && hit.distance < best_t {
                best_t = hit.distance;
                best = list[i];
            }
        }
    }

    return best, best_t;
}

// Picks with the pointer at a pixel of the viewport and selects the result: a click selects only
// the entity, shift or ctrl adds it to the selection or takes it out, and a click on nothing clears.
click_select :: (ed: *Editor, px: float, py: float, additive: bool) -> Entity {
    ray := camera_pixel_ray(ed.camera, ed.viewport.width, ed.viewport.height, px, py);
    hit := pick_entity(ed.game, ray);

    if additive {
        if is_valid(hit) toggle_select(ed, hit);
    } else {
        select_only(ed, hit);
    }

    return hit;
}

// Sets an entity's transform from a world transform (through its parent), undoably.
set_world_transform :: (ed: *Editor, e: Entity, world_target: Transform) -> bool {
    world := *ed.game.world;
    if !has(world, e, Transform) return false;

    parent := parent_of(world, e);
    parent_world := ifx is_valid(parent) then world_transform(world, parent) else Transform.{};
    local := local_from_world(parent_world, world_target);

    return set_local_transform(ed, e, local);
}

// Sets an entity's local `Transform`, undoably (merging during a drag).
set_local_transform :: (ed: *Editor, e: Entity, local: Transform) -> bool {
    field := Field.{ name = "Transform", label = "Transform", kind = .HEADER, offset = 0, size = size_of(Transform) };
    value := local;

    return set_field_bytes(ed, component_target(e, component_id(Transform)), field, bytes_of(*value));
}

// Draws the editor's world-space overlays with debug lines: the ground grid, an outline around each
// selected entity, and what selected lights, cameras and colliders reach.
draw_viewport_overlays :: (ed: *Editor) {
    game := ed.game;
    debug := *game.debug;

    if ed.show_grid draw_editor_grid(ed);

    for ed.selection {
        if !alive(*game.world, it) || !has(*game.world, it, World_Matrix) continue;

        matrix := get(*game.world, it, World_Matrix);
        color := ifx it == ed.primary then Color.{ 1, 0.62, 0.12, 1 } else Color.{ 1, 0.78, 0.4, 0.75 };

        bounds := pick_bounds(game, it);
        placed := matrix.transform;
        placed.position = transform_point(placed, center(bounds));
        oriented_box(debug, placed, half_extents(bounds), color);

        if ed.show_scene_gizmos draw_component_gizmos(ed, it, matrix.transform);
    }
}

// A grid on the ground that follows the camera: one-metre cells near it, ten-metre cells further
// out, and the x and z axes in their colours.
draw_editor_grid :: (ed: *Editor) {
    debug := *ed.game.debug;
    pivot := camera_pivot(ed.camera);
    height := abs(ed.camera.position.y) + ifx ed.camera.orthographic then ed.camera.ortho_size else 0.0;

    step := 1.0;

    while height > step * 25 step *= 10;

    minor := Color.{ 0.3, 0.32, 0.36, 0.35 };
    major := Color.{ 0.22, 0.24, 0.28, 0.6 };
    CELLS :: 40;
    extent := step * CELLS;

    cx := floor(pivot.x / (step * 10)) * step * 10;
    cz := floor(pivot.z / (step * 10)) * step * 10;

    for i: -CELLS..CELLS {
        offset := cast(float) i * step;
        color := ifx i % 10 == 0 then major else minor;
        x := cx + offset;
        z := cz + offset;

        // The axes themselves are drawn below in colour.
        if abs(x) > step * 0.01 line(debug, .{ x, 0, cz - extent }, .{ x, 0, cz + extent }, color);
        if abs(z) > step * 0.01 line(debug, .{ cx - extent, 0, z }, .{ cx + extent, 0, z }, color);
    }

    line(debug, .{ cx - extent, 0, 0 }, .{ cx + extent, 0, 0 }, .{ 0.94, 0.3, 0.32, 0.8 });
    line(debug, .{ 0, 0, cz - extent }, .{ 0, 0, cz + extent }, .{ 0.26, 0.55, 0.98, 0.8 });
}

// Outlines what a selected entity's components reach: a light's range and cone, a camera's frustum,
// a collider's shape.
draw_component_gizmos :: (ed: *Editor, e: Entity, placed: Transform) {
    world := *ed.game.world;
    debug := *ed.game.debug;
    forward := placed.rotation * .{ 0, 0, -1 };
    right := placed.rotation * .{ 1, 0, 0 };
    up := placed.rotation * .{ 0, 1, 0 };
    p := placed.position;

    light := get(world, e, Light);

    if light {
        color := Color.{ 1, 0.9, 0.45, 0.85 };

        if light.kind == {
            case .POINT;
                sphere(debug, p, light.range, color, 40);
            case .SPOT;
                SIDES :: 24;
                radius := light.range * tan(radians(light.outer_angle));
                end := p + forward * light.range;
                previous: Vec3;

                for i: 0..SIDES {
                    s, c := dsincos(cast(float) i / SIDES * TAU);
                    rim := end + (right * c + up * s) * radius;

                    if i % 6 == 0 line(debug, p, rim, color);
                    if i > 0 line(debug, previous, rim, color);

                    previous = rim;
                }
            case .DIRECTIONAL;
                for i: 0..4 {
                    s, c := dsincos(cast(float) i / 5 * TAU);
                    from := p + (right * c + up * s) * 0.35;
                    arrow(debug, from, from + forward * 1.6, color);
                }
        }
    }

    camera := get(world, e, Camera);
    if camera {
        color := Color.{ 0.85, 0.88, 0.95, 0.85 };
        aspect := cast(float) max(ed.viewport.width, 1) / max(ed.viewport.height, 1);
        far := 6.0;

        corners: [8] Vec3;

        for i: 0..1 {
            depth := ifx i == 0 then camera.near else far;
            half_h := ifx camera.projection == .ORTHOGRAPHIC then camera.ortho_size else depth * tan(radians(camera.fov) * 0.5);
            half_w := half_h * aspect;
            center := p + forward * depth;

            corners[i * 4 + 0] = center - right * half_w - up * half_h;
            corners[i * 4 + 1] = center + right * half_w - up * half_h;
            corners[i * 4 + 2] = center + right * half_w + up * half_h;
            corners[i * 4 + 3] = center - right * half_w + up * half_h;
        }

        for i: 0..3 {
            line(debug, corners[i], corners[(i + 1) % 4], color);
            line(debug, corners[4 + i], corners[4 + (i + 1) % 4], color);
            line(debug, corners[i], corners[4 + i], color);
        }
    }

    collider := get(world, e, Collider);
    if collider {
        color := Color.{ 0.45, 1, 0.55, 0.9 };
        center := transform_point(placed, collider.offset);

        if collider.shape == {
            case .BOX;
                shaped := placed;
                shaped.position = center;
                oriented_box(debug, shaped, collider.size * 0.5, color);
            case .SPHERE;
                scale := max(placed.scale.x, max(placed.scale.y, placed.scale.z));

                sphere(debug, center, collider.radius * scale, color);
            case .CAPSULE;
                scale := max(placed.scale.x, placed.scale.z);
                half := up * (collider.height * 0.5 * placed.scale.y);
                radius := collider.radius * scale;

                sphere(debug, center + half, radius, color, 16);
                sphere(debug, center - half, radius, color, 16);

                for i: 0..3 {
                    s, c := dsincos(cast(float) i / 4 * TAU);
                    side := (right * c + forward * s) * radius;
                    line(debug, center + half + side, center - half + side, color);
                }
            case .CONVEX_HULL; #through;
            case .TRIANGLE_MESH; // no outline: the collider's mesh already shows its shape
        }
    }
}
