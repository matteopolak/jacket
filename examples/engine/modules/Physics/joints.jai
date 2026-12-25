// Joints: constraints between two bodies. Each joint turns into a handful of scalar "rows" every
// step (see solver.jai); this file holds the joint data and how rows are built from it.

// The kinds of joint.
Joint_Type :: enum u8 {
    FIXED; // no relative motion
    HINGE; // rotation about one axis; optional angle limit and motor
    BALL; // rotation about a point; optional swing cone
    SLIDER; // translation along one axis; optional limit and motor
    DISTANCE; // keeps two anchors a distance apart, or between a minimum and a maximum
}

// A joint's description. Make one with `joint_fixed`, `joint_hinge`, `joint_ball`, `joint_slider` or
// `joint_distance`, adjust its limit and motor fields, then `add_joint`.
//
// ```jai
// desc := joint_hinge(door, frame, .{ 0, 0, 0 }, .{ 0, 1, 0 });
// desc.limit_enabled = true;
// desc.lower = -1.2;
// desc.upper = 1.2;
// hinge := add_joint(world, desc);
// ```
Joint_Desc :: struct {
    type: Joint_Type;
    a: Body_Id;
    b: Body_Id;
    anchor_a: Vec3; // world space, at creation
    anchor_b: Vec3;
    axis: Vec3 = .{ 0, 1, 0 }; // world space, at creation
    limit_enabled: bool;
    lower: float; // hinge angle, slider position or minimum distance
    upper: float;
    motor_enabled: bool;
    motor_speed: float; // radians or meters per second
    max_motor_force: float = 1000000; // force or torque the motor may apply
    cone_enabled: bool; // ball joints: limits the swing away from the creation axis
    cone_angle: float = 0.78;
    collide_connected: bool; // whether the two bodies still collide with each other
}

// A fixed joint holding `a` and `b` in their current pose, with the anchor at the world point.
joint_fixed :: (a: Body_Id, b: Body_Id, anchor: Vec3) -> Joint_Desc {
    return .{ type = .FIXED, a = a, b = b, anchor_a = anchor, anchor_b = anchor };
}

// A hinge about the world-space `axis` through `anchor`.
joint_hinge :: (a: Body_Id, b: Body_Id, anchor: Vec3, axis: Vec3) -> Joint_Desc {
    return .{ type = .HINGE, a = a, b = b, anchor_a = anchor, anchor_b = anchor, axis = vnorm(axis) };
}

// A ball joint at the world point `anchor`.
joint_ball :: (a: Body_Id, b: Body_Id, anchor: Vec3) -> Joint_Desc {
    return .{ type = .BALL, a = a, b = b, anchor_a = anchor, anchor_b = anchor };
}

// A slider along the world-space `axis`, through `anchor`.
joint_slider :: (a: Body_Id, b: Body_Id, anchor: Vec3, axis: Vec3) -> Joint_Desc {
    return .{ type = .SLIDER, a = a, b = b, anchor_a = anchor, anchor_b = anchor, axis = vnorm(axis) };
}

// A distance joint between two world-space anchors; the length is kept between `min_length` and
// `max_length`.
joint_distance :: (a: Body_Id, b: Body_Id, anchor_a: Vec3, anchor_b: Vec3, min_length: float, max_length: float) -> Joint_Desc {
    return .{ type = .DISTANCE, a = a, b = b, anchor_a = anchor_a, anchor_b = anchor_b, limit_enabled = true, lower = min_length, upper = max_length };
}

JOINT_MAX_ROWS :: 10;

// A joint in the world, with its anchors and axes in each body's local frame.
Joint :: struct {
    id: Joint_Id;
    type: Joint_Type;
    a: Body_Id;
    b: Body_Id;
    local_a: Vec3;
    local_b: Vec3;
    axis_a: Vec3;
    axis_b: Vec3;
    perp_a: Vec3; // a direction perpendicular to the axis, to measure the hinge angle from
    perp_b: Vec3;
    ref_rot: Quat; // rotation of b relative to a when the joint was made
    limit_enabled: bool;
    lower: float;
    upper: float;
    motor_enabled: bool;
    motor_speed: float;
    max_motor_force: float;
    cone_enabled: bool;
    cone_angle: float;
    collide_connected: bool;
    lambda: [JOINT_MAX_ROWS] float; // accumulated impulses of the rows, for warm starting
}

// Adds a joint between two live bodies. Returns an invalid id if either body is gone.
add_joint :: (world: *Physics_World, desc: Joint_Desc) -> Joint_Id {
    ia := dense_index(world, desc.a);
    ib := dense_index(world, desc.b);

    if ia < 0 || ib < 0 || ia == ib return .{};

    s := *world.bodies;
    j: Joint;
    j.type = desc.type;
    j.a = desc.a;
    j.b = desc.b;
    j.limit_enabled = desc.limit_enabled;
    j.lower = desc.lower;
    j.upper = desc.upper;
    j.motor_enabled = desc.motor_enabled;
    j.motor_speed = desc.motor_speed;
    j.max_motor_force = desc.max_motor_force;
    j.cone_enabled = desc.cone_enabled;
    j.cone_angle = desc.cone_angle;
    j.collide_connected = desc.collide_connected;

    // Anchors in each body's origin frame.
    j.local_a = conjugate(s.rot[ia]) * (desc.anchor_a - s.origin[ia]);
    j.local_b = conjugate(s.rot[ib]) * (desc.anchor_b - s.origin[ib]);
    axis := vnorm(desc.axis);
    if vlen2(axis) < 0.5 axis = .{ 0, 1, 0 };

    j.axis_a = conjugate(s.rot[ia]) * axis;
    j.axis_b = conjugate(s.rot[ib]) * axis;

    p, _ := tangents(axis);

    j.perp_a = conjugate(s.rot[ia]) * p;
    j.perp_b = conjugate(s.rot[ib]) * p;
    j.ref_rot = conjugate(s.rot[ia]) * s.rot[ib];

    slot: u32;

    if world.joint_free.count > 0 {
        slot = world.joint_free[world.joint_free.count - 1];
        world.joint_free.count -= 1;
    } else {
        slot = cast(u32) world.joint_generation.count;
        push(*world.joint_generation, 0, *world.allocs);
        push(*world.joint_dense, -1, *world.allocs);
    }

    world.joint_generation[slot] += 1;
    world.joint_dense[slot] = cast(s32) world.joints.count;
    j.id = .{ slot, world.joint_generation[slot] };
    push(*world.joints, j, *world.allocs);

    rebuild_joint_pairs(world);
    wake_dense(world, ia);
    wake_dense(world, ib);

    return j.id;
}

// The dense index of a joint, or -1.
joint_index :: (world: *Physics_World, id: Joint_Id) -> s32 {
    if id.generation == 0 || id.index >= cast(u32) world.joint_generation.count return -1;
    if world.joint_generation[id.index] != id.generation return -1;
    return world.joint_dense[id.index];
}

// Removes a joint and wakes the bodies it held.
remove_joint :: (world: *Physics_World, id: Joint_Id) {
    i := joint_index(world, id);
    if i >= 0 remove_joint_at(world, i);
}

// Removes the joint at dense index `i`, waking its bodies.
remove_joint_at :: (world: *Physics_World, i: int) {
    wake_joint_bodies(world, i);

    j := world.joints[i];
    last := world.joints.count - 1;

    if i != last {
        world.joints[i] = world.joints[last];
        world.joint_dense[world.joints[i].id.index] = cast(s32) i;
    }

    world.joints.count -= 1;
    world.joint_dense[j.id.index] = -1;
    if world.joint_generation[j.id.index] < world.generation_limit array_add(*world.joint_free, j.id.index);

    rebuild_joint_pairs(world);
}

// Changes a joint's limit.
set_joint_limit :: (world: *Physics_World, id: Joint_Id, enabled: bool, lower: float, upper: float) {
    i := joint_index(world, id);
    if i < 0 return;

    world.joints[i].limit_enabled = enabled;
    world.joints[i].lower = lower;
    world.joints[i].upper = upper;
    wake_joint_bodies(world, i);
}

// Wakes both bodies of a joint, so that a changed motor or limit takes effect.
wake_joint_bodies :: (world: *Physics_World, i: s64) {
    for id: Body_Id.[world.joints[i].a, world.joints[i].b] {
        d := dense_index(world, id);
        if d >= 0 wake_dense(world, d);
    }
}

// Changes a joint's motor.
set_joint_motor :: (world: *Physics_World, id: Joint_Id, enabled: bool, speed: float, max_force: float) {
    i := joint_index(world, id);
    if i < 0 return;

    world.joints[i].motor_enabled = enabled;
    world.joints[i].motor_speed = speed;
    world.joints[i].max_motor_force = max_force;
    wake_joint_bodies(world, i);
}

// The current angle of a hinge joint (radians), or the position of a slider (meters), or the length of
// a distance joint.
get_joint_value :: (world: *Physics_World, id: Joint_Id) -> float {
    i := joint_index(world, id);
    if i < 0 return 0;
    return joint_value(world, *world.joints[i]);
}

// The anchors of a joint in world space, for drawing and tests.
get_joint_anchors :: (world: *Physics_World, id: Joint_Id) -> Vec3, Vec3 {
    i := joint_index(world, id);
    if i < 0 return .{}, .{};

    j := *world.joints[i];
    ia := dense_index(world, j.a);
    ib := dense_index(world, j.b);
    s := *world.bodies;

    return s.origin[ia] + s.rot[ia] * j.local_a, s.origin[ib] + s.rot[ib] * j.local_b;
}

// How many joints exist.
joint_count :: (world: *Physics_World) -> int {
    return world.joints.count;
}

#scope_module

// Rebuilds the sorted list of body pairs that joints hold together (they do not collide).
rebuild_joint_pairs :: (world: *Physics_World) {
    world.joint_pairs.count = 0;

    for j: world.joints if !j.collide_connected {
        lo := min(j.a.index, j.b.index);
        hi := max(j.a.index, j.b.index);
        push(*world.joint_pairs, ((cast(u64) lo) << 32) | cast(u64) hi, *world.allocs);
    }

    sort_u64(world.joint_pairs);
}

// Whether a joint stops the two body slots from colliding.
joint_blocks_pair :: (world: *Physics_World, key: u64) -> bool {
    lo := 0;
    hi := world.joint_pairs.count - 1;

    while lo <= hi {
        mid := (lo + hi) / 2;
        k := world.joint_pairs[mid];

        if k == key return true;
        if k < key lo = mid + 1;
        else hi = mid - 1;
    }

    return false;
}

// The joint's primary coordinate: hinge angle, slider position or distance.
joint_value :: (world: *Physics_World, j: *Joint) -> float {
    ia := dense_index(world, j.a);
    ib := dense_index(world, j.b);
    s := *world.bodies;
    qa := s.rot[ia];
    qb := s.rot[ib];

    if j.type == .HINGE {
        axis := qa * j.axis_a;
        pa := qa * j.perp_a;
        pb := qb * j.perp_b;
        return datan2(dot(cross(pa, pb), axis), dot(pa, pb));
    }

    anchor_a := s.origin[ia] + qa * j.local_a;
    anchor_b := s.origin[ib] + qb * j.local_b;

    if j.type == .SLIDER return dot(qa * j.axis_a, anchor_b - anchor_a);
    if j.type == .DISTANCE return vlen(anchor_b - anchor_a);

    return 0;
}
