// The world: body storage, handles, and the body API.

// Flags kept per body.
Body_Flags :: enum_flags u32 {
    SENSOR;
    CCD;
    LOCK_ROTATION;
    ALLOW_SLEEP;
    ASLEEP;
    WAKE_REQUEST;
}

// Dense structure-of-arrays storage of every body. Index `i` of every array is the same body;
// removing a body moves the last one into its place.
Body_Store :: struct {
    id: [..] Body_Id;
    kind: [..] Body_Kind;
    flags: [..] Body_Flags;
    shape: [..] Shape_Id;
    com: [..] Vec3; // center of mass in world space: the integrated position
    origin: [..] Vec3; // where the shape's origin is, derived from `com`
    rot: [..] Quat;
    lin_vel: [..] Vec3;
    ang_vel: [..] Vec3;
    force: [..] Vec3;
    torque: [..] Vec3;
    com_local: [..] Vec3;
    inv_mass: [..] float;
    inv_inertia_local: [..] Mat3;
    inv_inertia: [..] Mat3; // world space, derived each step
    friction: [..] float;
    restitution: [..] float;
    lin_damp: [..] float;
    ang_damp: [..] float;
    gravity_scale: [..] float;
    layer: [..] u32;
    mask: [..] u32;
    user_data: [..] u64;
    sleep_timer: [..] float;
    box: [..] Aabb3;
    fat: [..] Aabb3;
    island: [..] s32;
}

// Appends a default item to every array of the store.
store_push :: (s: *Body_Store) {
    #insert -> string {
        sb: String_Builder;
        for m: type_info(Body_Store).members print_to_builder(*sb, "    array_add(*s.%);\n", m.name);
        return builder_to_string(*sb);
    }
}

// Moves the last item into slot `i` of every array and shortens them.
store_swap_remove :: (s: *Body_Store, i: int) {
    #insert -> string {
        sb: String_Builder;
        for m: type_info(Body_Store).members print_to_builder(*sb, "    s.%1[i] = s.%1[s.%1.count - 1]; s.%1.count -= 1;\n", m.name);
        return builder_to_string(*sb);
    }
}

// Releases every array of the store.
store_free :: (s: *Body_Store) {
    #insert -> string {
        sb: String_Builder;
        for m: type_info(Body_Store).members print_to_builder(*sb, "    array_free(s.%);\n", m.name);
        return builder_to_string(*sb);
    }
}

// Reserves room for `n` bodies in every array, so adding them allocates nothing.
store_reserve :: (s: *Body_Store, n: int) {
    #insert -> string {
        sb: String_Builder;
        for m: type_info(Body_Store).members print_to_builder(*sb, "    array_reserve(*s.%, n);\n", m.name);
        return builder_to_string(*sb);
    }
}

// The simulation.
Physics_World :: struct {
    settings: Physics_Settings;
    stats: Physics_Stats;

    shapes: [..] *Shape;
    bodies: Body_Store;
    slot_generation: [..] u32;
    // A slot whose generation reaches this is retired when released, so a stale handle never turns valid again.
    // Lower it before the first body or joint is added to retire slots sooner.
    generation_limit: u32 = 0xffffffff;
    slot_dense: [..] s32;
    free_slots: [..] u32;

    joints: [..] Joint;
    joint_generation: [..] u32;
    joint_dense: [..] s32;
    joint_free: [..] u32;
    joint_pairs: [..] u64; // sorted keys of body pairs a joint holds together

    tree: Bvh(3, float32, s32); // the broadphase: each body's fat box, by body slot
    tree_allocations: s32; // allocations the tree made, counted by `tree_allocator`
    tree_backing: Allocator; // where the tree's memory comes from
    manifolds: [..] Manifold;
    merged_manifolds: [..] Manifold;
    new_manifolds: [..] Manifold;
    events: [..] Contact_Event;

    accumulator: float;
    step_count: u64;
    allocs: s32;

    // Scratch reused every step.
    pairs: [..] u64;
    query_hits: [..] s32;
    tri_ids: [..] s32;
    parent: [..] s32;
    island_root: [..] s32;
    island_cursor: [..] s32;
    island_body_start: [..] s32;
    island_bodies: [..] s32;
    ccd_start: [..] Vec3;
    ccd_flag: [..] bool;
    island_awake: [..] bool;
    island_sleepy: [..] bool;
    island_wake: [..] bool;
    island_contact_start: [..] s32;
    island_joint_start: [..] s32;
    contact_cons: [..] Contact_Constraint;
    joint_order: [..] s32;
    rows: [..] Row;
    tri_poly: Poly;
}

// Creates a world.
//
// ```jai
// world := create_world(.{ gravity = .{ 0, -9.81, 0 } });
// defer close(world);
// floor_shape := create_shape_box(world, .{ 20, 0.5, 20 });
// floor := add_body(world, .{ shape = floor_shape, kind = .STATIC });
// ```
create_world :: (settings := Physics_Settings.{}) -> *Physics_World {
    world := New(Physics_World);
    world.settings = settings;
    world.tree_backing = context.allocator;
    build(*world.tree, .[], allocator = tree_allocator(world));

    // The triangle's polyhedron: one face each way, so the SAT test handles it like any hull.
    tp := *world.tri_poly;
    for 0..2 array_add(*tp.verts, Vec3.{});

    array_add(*tp.face_normal, Vec3.{ 0, 1, 0 });
    array_add(*tp.face_normal, Vec3.{ 0, -1, 0 });
    array_add(*tp.face_offset, 0);
    array_add(*tp.face_offset, 0);
    array_add(*tp.face_start, 0);
    array_add(*tp.face_start, 3);
    array_add(*tp.face_count, 3);
    array_add(*tp.face_count, 3);
    for i: s32.[0, 1, 2, 0, 2, 1] array_add(*tp.face_index, i);
    for e: Poly_Edge.[.{ 0, 1, 0, 1 }, .{ 1, 2, 0, 1 }, .{ 0, 2, 0, 1 }] array_add(*tp.edges, e);

    return world;
}

// Frees the world, its shapes and everything in it.
close :: (world: *Physics_World) {
    for s: world.shapes if s destroy_shape_data(s);

    array_free(world.shapes);
    store_free(*world.bodies);
    array_free(world.slot_generation);
    array_free(world.slot_dense);
    array_free(world.free_slots);
    array_free(world.joints);
    array_free(world.joint_generation);
    array_free(world.joint_dense);
    array_free(world.joint_free);
    array_free(world.joint_pairs);
    free(*world.tree);
    array_free(world.manifolds);
    array_free(world.new_manifolds);
    array_free(world.events);
    array_free(world.pairs);
    array_free(world.query_hits);
    array_free(world.tri_ids);
    array_free(world.parent);
    array_free(world.island_root);
    array_free(world.island_cursor);
    array_free(world.island_body_start);
    array_free(world.island_bodies);
    array_free(world.ccd_start);
    array_free(world.ccd_flag);
    array_free(world.merged_manifolds);
    array_free(world.island_awake);
    array_free(world.island_sleepy);
    array_free(world.island_wake);
    array_free(world.island_contact_start);
    array_free(world.island_joint_start);
    array_free(world.contact_cons);
    array_free(world.joint_order);
    array_free(world.rows);
    free_poly(*world.tri_poly);
    free(world);
}

// The dense index of a body, or -1 if the handle is stale or invalid.
dense_index :: (world: *Physics_World, id: Body_Id) -> s32 {
    if id.generation == 0 || id.index >= cast(u32) world.slot_generation.count return -1;
    if world.slot_generation[id.index] != id.generation return -1;
    return world.slot_dense[id.index];
}

// Whether `id` names a live body.
is_valid :: (world: *Physics_World, id: Body_Id) -> bool {
    return dense_index(world, id) >= 0;
}

// How many bodies exist.
body_count :: (world: *Physics_World) -> int {
    return world.bodies.id.count;
}

// The body at position `i` of the dense order (the order the simulation visits them in).
body_at :: (world: *Physics_World, i: int) -> Body_Id {
    return world.bodies.id[i];
}

// Adds a body.
//
// ```jai
// world := create_world();
// defer close(world);
// ball := add_body(world, .{ shape = create_shape_sphere(world, 0.5), position = .{ 0, 3, 0 } });
// assert(is_valid(world, ball));
// ```
add_body :: (world: *Physics_World, desc: Body_Desc) -> Body_Id {
    shape := get_shape(world, desc.shape);
    if !shape return .{};

    s := *world.bodies;
    dense := cast(s32) s.id.count;

    store_push(s);

    slot: u32;

    if world.free_slots.count > 0 {
        slot = world.free_slots[world.free_slots.count - 1];
        world.free_slots.count -= 1;
    } else {
        slot = cast(u32) world.slot_generation.count;
        push(*world.slot_generation, 0, *world.allocs);
        push(*world.slot_dense, -1, *world.allocs);
    }

    world.slot_generation[slot] += 1;
    world.slot_dense[slot] = dense;
    id := Body_Id.{ slot, world.slot_generation[slot] };

    flags: Body_Flags;

    if desc.sensor flags |= .SENSOR;
    if desc.ccd flags |= .CCD;
    if desc.lock_rotation flags |= .LOCK_ROTATION;
    if desc.allow_sleep flags |= .ALLOW_SLEEP;
    if desc.start_asleep && desc.kind == .DYNAMIC flags |= .ASLEEP;

    rotation := normalize_or(desc.rotation, Quat.IDENTITY);

    s.id[dense] = id;
    s.kind[dense] = desc.kind;
    s.flags[dense] = flags;
    s.shape[dense] = desc.shape;
    s.rot[dense] = rotation;
    s.origin[dense] = desc.position;
    s.com_local[dense] = shape.mass.com;
    s.com[dense] = desc.position + rotation * shape.mass.com;
    s.lin_vel[dense] = ifx desc.kind == .STATIC then Vec3.{} else desc.linear_velocity;
    s.ang_vel[dense] = ifx desc.kind == .STATIC then Vec3.{} else desc.angular_velocity;
    s.friction[dense] = desc.friction;
    s.restitution[dense] = desc.restitution;
    s.lin_damp[dense] = desc.linear_damping;
    s.ang_damp[dense] = desc.angular_damping;
    s.gravity_scale[dense] = desc.gravity_scale;
    s.layer[dense] = desc.layer;
    s.mask[dense] = desc.mask;
    s.user_data[dense] = desc.user_data;
    s.island[dense] = -1;

    set_mass_from_shape(world, dense, desc.density);
    update_body_boxes(world, dense, true);

    margin := world.settings.fat_aabb_margin;

    s.fat[dense] = inflate(s.box[dense], margin);
    insert(*world.tree, cast(s32) slot, s.fat[dense]);
    world.allocs += world.tree_allocations;
    world.tree_allocations = 0;

    return id;
}

// Removes a body, its joints, and any contact it was part of (the END events still go out). What touched it or hung
// from it wakes up.
remove_body :: (world: *Physics_World, id: Body_Id) {
    i := dense_index(world, id);
    if i < 0 return;

    s := *world.bodies;

    delete(*world.tree, cast(s32) s.id[i].index);

    // Joints holding this body go too.
    j := world.joints.count - 1;
    while j >= 0 {
        if world.joints[j].a == id || world.joints[j].b == id remove_joint_at(world, j);
        j -= 1;
    }

    // Close its contacts: report the end of touching ones and drop them.
    keep := 0;

    for m, mi: world.manifolds {
        if m.a == id.index || m.b == id.index {
            if m.flags & .TOUCHING {
                emit_manifold_end(world, *world.manifolds[mi]);

                // A sensor holds nothing up.
                other := ifx m.a == id.index then m.b else m.a;
                if !(m.flags & .SENSOR) wake_dense(world, world.slot_dense[other]);
            }

            continue;
        }

        world.manifolds[keep] = m;
        keep += 1;
    }

    world.manifolds.count = keep;

    last := s.id.count - 1;
    moved := s.id[last];

    store_swap_remove(s, i);
    if i != last world.slot_dense[moved.index] = cast(s32) i;

    world.slot_dense[id.index] = -1;
    if world.slot_generation[id.index] < world.generation_limit array_add(*world.free_slots, id.index);
}

// Recomputes inverse mass and inertia of a body from its shape and density.
set_mass_from_shape :: (world: *Physics_World, i: s32, density: float) {
    s := *world.bodies;
    shape := get_shape(world, s.shape[i]);

    if s.kind[i] != .DYNAMIC || density <= 0 {
        s.inv_mass[i] = 0;
        s.inv_inertia_local[i] = Mat3.ZERO;
        s.inv_inertia[i] = Mat3.ZERO;
        return;
    }

    mass := shape.mass.volume * density;

    s.inv_mass[i] = ifx mass > EPSILON then 1 / mass else 0;

    if s.flags[i] & .LOCK_ROTATION {
        s.inv_inertia_local[i] = Mat3.ZERO;
    } else {
        s.inv_inertia_local[i] = mat3_inverse(shape.mass.inertia * density);
    }

    rm := from_quat(Mat3, s.rot[i]);

    s.inv_inertia[i] = mat3_rotated(rm, s.inv_inertia_local[i]);
}

// Recomputes the derived origin, world inertia and boxes of a body after it moved.
update_body_boxes :: (world: *Physics_World, i: s32, with_inertia: bool) {
    s := *world.bodies;
    shape := get_shape(world, s.shape[i]);

    s.origin[i] = s.com[i] - (s.rot[i] * s.com_local[i]);
    s.box[i] = shape_world_box(shape, s.origin[i], s.rot[i]);

    if with_inertia && s.inv_mass[i] > 0 {
        rm := from_quat(Mat3, s.rot[i]);
        s.inv_inertia[i] = mat3_rotated(rm, s.inv_inertia_local[i]);
    }
}

// The allocator of the broadphase tree: the world's, counting into `world.tree_allocations` so that
// `Physics_Stats.allocations_this_step` sees the tree grow.
tree_allocator :: (world: *Physics_World) -> Allocator {
    return .{ tree_allocator_proc, world };
}

tree_allocator_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    world := cast(*Physics_World) allocator_data;
    if mode == .ALLOCATE || mode == .RESIZE world.tree_allocations += 1;
    return world.tree_backing.proc(mode, size, old_size, old_memory, world.tree_backing.data);
}

// Appends to `world.query_hits` the slot of every body whose fat box overlaps `box`, in no
// particular order, counting a growth of the array as an allocation.
query_tree :: (world: *Physics_World, box: Aabb3) {
    allocated := world.query_hits.allocated;
    query(*world.tree, box, *world.query_hits);
    if world.query_hits.allocated != allocated world.allocs += 1;
}

// Moves a body's broadphase leaf if its box left the fat box.
refit_proxy :: (world: *Physics_World, i: s32) {
    s := *world.bodies;
    if contains(s.fat[i], s.box[i]) return;

    s.fat[i] = inflate(s.box[i], world.settings.fat_aabb_margin);
    move(*world.tree, cast(s32) s.id[i].index, s.fat[i]);
}

// The box around `shape` placed at `pos`, `rot`.
shape_world_box :: (shape: *Shape, pos: Vec3, rot: Quat) -> Aabb3 {
    if shape.type == .COMPOUND {
        box: Aabb3;

        for c: shape.children {
            cp := pos + rot * c.position;
            box = merge(box, shape_world_box(c.shape, cp, rot * c.rotation));
        }

        return box;
    }

    if shape.type == .SPHERE {
        r := Vec3.{ shape.radius, shape.radius, shape.radius };
        return .{ pos - r, pos + r };
    }

    if shape.type == .CAPSULE {
        axis := rot * .{ 0, shape.half_height, 0 };
        r := Vec3.{ shape.radius, shape.radius, shape.radius };
        return .{ min(pos - axis, pos + axis) - r, max(pos - axis, pos + axis) + r };
    }

    if shape.type == .HULL {
        box: Aabb3;
        for v: shape.poly.verts box = merge(box, pos + rot * v);
        return box;
    }

    m := from_quat(Mat3, rot);
    center := (shape.bounds.min + shape.bounds.max) * 0.5;
    h := (shape.bounds.max - shape.bounds.min) * 0.5;
    c := pos + m * center;
    e := abs(m.cols[0]) * h.x + abs(m.cols[1]) * h.y + abs(m.cols[2]) * h.z;

    return .{ c - e, c + e };
}

// The position of the body's origin (where its shape's origin is).
get_position :: (world: *Physics_World, id: Body_Id) -> Vec3 {
    i := dense_index(world, id);
    if i < 0 return .{};
    return world.bodies.origin[i];
}

// Moves a body's origin. The body wakes.
set_position :: (world: *Physics_World, id: Body_Id, p: Vec3) {
    i := dense_index(world, id);
    if i < 0 return;

    s := *world.bodies;
    s.com[i] = p + s.rot[i] * s.com_local[i];
    update_body_boxes(world, i, false);
    refit_proxy(world, i);
    wake_dense(world, i);
}

// The body's rotation.
get_rotation :: (world: *Physics_World, id: Body_Id) -> Quat {
    i := dense_index(world, id);
    if i < 0 return .{};
    return world.bodies.rot[i];
}

// Turns a body, keeping its origin where it is. The body wakes.
set_rotation :: (world: *Physics_World, id: Body_Id, q: Quat) {
    i := dense_index(world, id);
    if i < 0 return;

    s := *world.bodies;
    origin := s.origin[i];

    s.rot[i] = normalize_or(q, Quat.IDENTITY);
    s.com[i] = origin + s.rot[i] * s.com_local[i];
    update_body_boxes(world, i, true);
    refit_proxy(world, i);
    wake_dense(world, i);
}

// The body's transform (scale 1).
get_transform :: (world: *Physics_World, id: Body_Id) -> Transform {
    i := dense_index(world, id);
    if i < 0 return .{};
    return .{ position = world.bodies.origin[i], rotation = world.bodies.rot[i] };
}

// The body's center of mass in world space.
get_center_of_mass :: (world: *Physics_World, id: Body_Id) -> Vec3 {
    i := dense_index(world, id);
    if i < 0 return .{};
    return world.bodies.com[i];
}

// The body's linear velocity.
get_linear_velocity :: (world: *Physics_World, id: Body_Id) -> Vec3 {
    i := dense_index(world, id);
    if i < 0 return .{};
    return world.bodies.lin_vel[i];
}

// Sets the body's linear velocity and wakes it.
set_linear_velocity :: (world: *Physics_World, id: Body_Id, v: Vec3) {
    i := dense_index(world, id);
    if i < 0 || world.bodies.kind[i] == .STATIC return;
    world.bodies.lin_vel[i] = v;
    wake_dense(world, i);
}

// The body's angular velocity (radians per second about each axis).
get_angular_velocity :: (world: *Physics_World, id: Body_Id) -> Vec3 {
    i := dense_index(world, id);
    if i < 0 return .{};
    return world.bodies.ang_vel[i];
}

// Sets the body's angular velocity and wakes it.
set_angular_velocity :: (world: *Physics_World, id: Body_Id, w: Vec3) {
    i := dense_index(world, id);
    if i < 0 || world.bodies.kind[i] == .STATIC return;
    world.bodies.ang_vel[i] = w;
    wake_dense(world, i);
}

// Adds a force through the center of mass, for the next step only.
apply_force :: (world: *Physics_World, id: Body_Id, f: Vec3) {
    i := dense_index(world, id);
    if i < 0 || world.bodies.kind[i] != .DYNAMIC return;
    world.bodies.force[i] += f;
    wake_dense(world, i);
}

// Adds a force at a world-space point, for the next step only.
apply_force_at :: (world: *Physics_World, id: Body_Id, f: Vec3, point: Vec3) {
    i := dense_index(world, id);
    if i < 0 || world.bodies.kind[i] != .DYNAMIC return;

    world.bodies.force[i] += f;
    world.bodies.torque[i] += cross(point - world.bodies.com[i], f);
    wake_dense(world, i);
}

// Adds a torque, for the next step only.
apply_torque :: (world: *Physics_World, id: Body_Id, t: Vec3) {
    i := dense_index(world, id);
    if i < 0 || world.bodies.kind[i] != .DYNAMIC return;
    world.bodies.torque[i] += t;
    wake_dense(world, i);
}

// Changes the linear velocity at once by `impulse / mass`.
apply_impulse :: (world: *Physics_World, id: Body_Id, impulse: Vec3) {
    i := dense_index(world, id);
    if i < 0 || world.bodies.kind[i] != .DYNAMIC return;
    world.bodies.lin_vel[i] += impulse * world.bodies.inv_mass[i];
    wake_dense(world, i);
}

// Applies an impulse at a world-space point, changing linear and angular velocity.
apply_impulse_at :: (world: *Physics_World, id: Body_Id, impulse: Vec3, point: Vec3) {
    i := dense_index(world, id);
    if i < 0 || world.bodies.kind[i] != .DYNAMIC return;

    s := *world.bodies;
    s.lin_vel[i] += impulse * s.inv_mass[i];
    s.ang_vel[i] += s.inv_inertia[i] * cross(point - s.com[i], impulse);
    wake_dense(world, i);
}

// Changes the angular velocity at once by `inverse_inertia * impulse`.
apply_angular_impulse :: (world: *Physics_World, id: Body_Id, impulse: Vec3) {
    i := dense_index(world, id);
    if i < 0 || world.bodies.kind[i] != .DYNAMIC return;
    world.bodies.ang_vel[i] += world.bodies.inv_inertia[i] * impulse;
    wake_dense(world, i);
}

// The body's mass (0 for static and kinematic bodies).
get_mass :: (world: *Physics_World, id: Body_Id) -> float {
    i := dense_index(world, id);
    if i < 0 || world.bodies.inv_mass[i] <= 0 return 0;
    return 1 / world.bodies.inv_mass[i];
}

// The `user_data` the body was made with (the engine maps it back to an entity).
get_user_data :: (world: *Physics_World, id: Body_Id) -> u64 {
    i := dense_index(world, id);
    if i < 0 return 0;
    return world.bodies.user_data[i];
}

// Changes a body's `user_data`.
set_user_data :: (world: *Physics_World, id: Body_Id, data: u64) {
    i := dense_index(world, id);
    if i >= 0 world.bodies.user_data[i] = data;
}

// The body's kind.
get_kind :: (world: *Physics_World, id: Body_Id) -> Body_Kind {
    i := dense_index(world, id);
    if i < 0 return .STATIC;
    return world.bodies.kind[i];
}

// Changes a body's collision layer and mask.
set_collision_filter :: (world: *Physics_World, id: Body_Id, layer: u32, mask: u32) {
    i := dense_index(world, id);
    if i < 0 return;

    world.bodies.layer[i] = layer;
    world.bodies.mask[i] = mask;
    wake_dense(world, i);
}

// Sets a body's friction and restitution.
set_material :: (world: *Physics_World, id: Body_Id, friction: float, restitution: float) {
    i := dense_index(world, id);
    if i < 0 return;
    world.bodies.friction[i] = friction;
    world.bodies.restitution[i] = restitution;
}

// Gives a dynamic body this mass, keeping its shape's inertia proportions.
set_mass :: (world: *Physics_World, id: Body_Id, mass: float) {
    i := dense_index(world, id);
    if i < 0 || mass <= EPSILON return;

    s := *world.bodies;
    if s.inv_mass[i] <= 0 return;

    scale := (1 / s.inv_mass[i]) / mass; // how much lighter the body gets

    s.inv_mass[i] *= scale;
    s.inv_inertia_local[i] = s.inv_inertia_local[i] * scale;
    s.inv_inertia[i] = s.inv_inertia[i] * scale;
    wake_dense(world, i);
}

// Sets a body's linear and angular damping.
set_damping :: (world: *Physics_World, id: Body_Id, linear: float, angular: float) {
    i := dense_index(world, id);
    if i < 0 return;
    world.bodies.lin_damp[i] = linear;
    world.bodies.ang_damp[i] = angular;
}

// Sets how much of gravity a body feels.
set_gravity_scale :: (world: *Physics_World, id: Body_Id, scale: float) {
    i := dense_index(world, id);
    if i < 0 return;
    world.bodies.gravity_scale[i] = scale;
    wake_dense(world, i);
}

// Whether the body is asleep.
is_asleep :: (world: *Physics_World, id: Body_Id) -> bool {
    i := dense_index(world, id);
    if i < 0 return false;
    return (world.bodies.flags[i] & .ASLEEP) != 0;
}

// Wakes a body (and, at the next step, everything it rests on or touches).
wake_body :: (world: *Physics_World, id: Body_Id) {
    i := dense_index(world, id);
    if i >= 0 wake_dense(world, i);
}

// Puts a dynamic body to sleep now.
sleep_body :: (world: *Physics_World, id: Body_Id) {
    i := dense_index(world, id);
    if i < 0 || world.bodies.kind[i] != .DYNAMIC return;

    s := *world.bodies;
    s.flags[i] |= .ASLEEP;
    s.lin_vel[i] = .{};
    s.ang_vel[i] = .{};
}

// How many shapes exist.
shape_count :: (world: *Physics_World) -> int {
    return world.shapes.count;
}

// The world-space box of a body.
get_aabb :: (world: *Physics_World, id: Body_Id) -> Aabb3 {
    i := dense_index(world, id);
    if i < 0 return .{};
    return world.bodies.box[i];
}

// Wakes a body by dense index and resets its sleep timer.
wake_dense :: (world: *Physics_World, i: s32) {
    s := *world.bodies;
    s.flags[i] &= ~ .ASLEEP;
    s.sleep_timer[i] = 0;
    s.flags[i] |= .WAKE_REQUEST;
}
