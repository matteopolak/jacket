// Creating, destroying, reading and changing bodies.

#scope_export

// Adds a body with one shape and returns its handle, or the zero handle when the shape is empty
// (a polygon with fewer than three corners, a chain with fewer than two points).
//
// Positions are those of the body's origin. The body's center of mass can differ from its origin
// (a polygon is not centered on itself); the world keeps track.
//
// ```jai
// world := create_world();
// defer close_world(world);
// ball := add_body(world, .{ position = Vec2.{ 0, 4 } }, circle_shape(0.5), .{ restitution = 0.4 });
// assert(body_position(world, ball) == Vec2.{ 0, 4 });
// ```
add_body :: (w: *World2D, def: Body_Def2D, shape: Shape2D, material := Material2D.{}) -> Body2D_Id {
    is_chain := shape.kind == .CHAIN;
    chain_points := shape.chain_points;

    if is_chain && chain_points.count < 2 && shape.count == 2 {
        chain_points = .{ 2, shape.points.data };
    }

    if is_chain {
        if chain_points.count < 2 return .{};
    } else if shape.count <= 0 {
        return .{};
    }

    bs: Body_Shape2D;
    bs.kind = shape.kind;
    bs.friction = material.friction;
    bs.restitution = material.restitution;
    bs.layer = material.layer;
    bs.mask = material.mask;
    bs.sensor = material.sensor;
    bs.one_way = material.one_way;
    bs.loop = shape.loop;
    bs.one_sided = shape.one_sided;

    md: Mass_Data2D;

    if is_chain {
        bs.chain_first = cast(s32) w.chain_points.count;
        bs.chain_count = cast(s32) chain_points.count;

        for p: chain_points {
            push(*w.chain_points, p, w.alloc);
            bs.extent = max(bs.extent, length(p));
        }
    } else {
        md = compute_mass(*shape, material.density);
        local := shape;

        for 0..shape.count - 1 {
            local.points[it] = shape.points[it] - md.center;
            bs.extent = max(bs.extent, length(local.points[it]));
        }

        bs.extent += shape.radius;
        bs.poly = poly_of(*local);
    }

    q := rot2(def.angle);
    mass: float;
    inertia: float;

    if def.kind == .DYNAMIC {
        mass = md.mass;
        inertia = md.inertia;

        if mass <= 0 {
            mass = 1;
            inertia = 1;
        }
    }

    slot: s32;

    if w.free_slots.count > 0 {
        slot = w.free_slots[w.free_slots.count - 1];
        w.free_slots.count -= 1;
    } else {
        slot = cast(s32) w.slot_dense.count;
        push(*w.slot_dense, -1, w.alloc);
        push(*w.slot_gen, 1, w.alloc);
    }

    dense := cast(s32) w.pos.count;

    w.slot_dense[slot] = dense;

    flags: u8;
    if def.awake || def.kind != .DYNAMIC flags |= BODY_AWAKE;
    if def.bullet flags |= BODY_BULLET;
    if def.allow_sleep flags |= BODY_ALLOW_SLEEP;
    if def.fixed_rotation flags |= BODY_FIXED_ROTATION;

    push(*w.body_slot, slot, w.alloc);
    push(*w.pos, def.position + rot_apply(q, md.center), w.alloc);
    push(*w.rot, q, w.alloc);
    push(*w.vel, def.linear_velocity, w.alloc);
    push(*w.ang_vel, def.angular_velocity, w.alloc);
    push(*w.force, .{}, w.alloc);
    push(*w.torque, 0, w.alloc);
    push(*w.mass, mass, w.alloc);
    push(*w.inv_mass, ifx mass > 0 then 1 / mass else 0, w.alloc);
    push(*w.inv_inertia, ifx inertia > 0 && !def.fixed_rotation then 1 / inertia else 0, w.alloc);
    push(*w.lin_damp, def.linear_damping, w.alloc);
    push(*w.ang_damp, def.angular_damping, w.alloc);
    push(*w.grav_scale, def.gravity_scale, w.alloc);
    push(*w.local_center, md.center, w.alloc);
    push(*w.kind, def.kind, w.alloc);
    push(*w.flags, flags, w.alloc);
    push(*w.sleep_time, 0, w.alloc);

    if def.awake || def.kind != .DYNAMIC {
        push(*w.sleep_island, -1, w.alloc);
    } else {
        push(*w.sleep_island, w.next_sleep_id, w.alloc);
        w.next_sleep_id += 1;
    }

    push(*w.user_data, def.user_data, w.alloc);
    push(*w.shape, bs, w.alloc);

    create_proxies(w, dense);

    return .{ cast(u32) slot, w.slot_gen[slot] };
}

// Destroys a body, its joints and its contacts. Bodies resting on it wake up. Stale handles are
// ignored.
//
// ```jai
// world := create_world();
// defer close_world(world);
// b := add_body(world, .{}, circle_shape(1));
// destroy_body(world, b);
// assert(body_count(world) == 0);
// ```
destroy_body :: (w: *World2D, id: Body2D_Id) {
    i := dense_of(w, id);
    if i < 0 return;

    slot := w.body_slot[i];

    // Joints go first, then contacts (waking whoever rested on this body).
    for *w.joints {
        joint := it;
        if joint.alive && (joint.slot_a == slot || joint.slot_b == slot) {
            destroy_joint_at(w, cast(s32) it_index);
        }
    }

    out := 0;

    for c: 0..w.contacts.count - 1 {
        contact := w.contacts[c];
        if contact.slot_a == slot || contact.slot_b == slot {
            other := ifx contact.slot_a == slot then contact.slot_b else contact.slot_a;

            if (contact.flags & CONTACT_TOUCHING) != 0 {
                wake_body(w, w.slot_dense[other]);
                add_contact_event(w, .END_TOUCH, contact, slot_id(w, contact.slot_a), slot_id(w, contact.slot_b));
            } else if (contact.flags & CONTACT_OVERLAP) != 0 {
                sensor_event(w, .SENSOR_END, contact);
            }

            continue;
        }

        w.contacts[out] = contact;
        out += 1;
    }

    w.contacts.count = out;

    destroy_proxies(w, i);

    last := cast(s32) w.pos.count - 1;
    if i != last {
        moved_slot := w.body_slot[last];
        w.slot_dense[moved_slot] = i;
    }

    swap_remove(*w.body_slot, i);
    swap_remove(*w.pos, i);
    swap_remove(*w.rot, i);
    swap_remove(*w.vel, i);
    swap_remove(*w.ang_vel, i);
    swap_remove(*w.force, i);
    swap_remove(*w.torque, i);
    swap_remove(*w.mass, i);
    swap_remove(*w.inv_mass, i);
    swap_remove(*w.inv_inertia, i);
    swap_remove(*w.lin_damp, i);
    swap_remove(*w.ang_damp, i);
    swap_remove(*w.grav_scale, i);
    swap_remove(*w.local_center, i);
    swap_remove(*w.kind, i);
    swap_remove(*w.flags, i);
    swap_remove(*w.sleep_time, i);
    swap_remove(*w.sleep_island, i);
    swap_remove(*w.user_data, i);
    swap_remove(*w.shape, i);

    w.slot_dense[slot] = -1;

    if w.slot_gen[slot] < w.generation_limit {
        w.slot_gen[slot] += 1;
        push(*w.free_slots, slot, w.alloc);
    }
}

// The body's origin in the world.
body_position :: (w: *World2D, id: Body2D_Id) -> Vec2 {
    i := dense_of(w, id);
    if i < 0 return .{};

    return w.pos[i] - rot_apply(w.rot[i], w.local_center[i]);
}

// The body's angle in radians.
body_angle :: (w: *World2D, id: Body2D_Id) -> float {
    i := dense_of(w, id);
    if i < 0 return 0;

    return rot_angle(w.rot[i]);
}

// The body's rotation as a cosine and sine.
body_rotation :: (w: *World2D, id: Body2D_Id) -> Rot2 {
    i := dense_of(w, id);
    if i < 0 return .{};

    return w.rot[i];
}

// The body's center of mass in the world.
body_center :: (w: *World2D, id: Body2D_Id) -> Vec2 {
    i := dense_of(w, id);
    if i < 0 return .{};

    return w.pos[i];
}

// The body's linear velocity (of its center of mass).
body_velocity :: (w: *World2D, id: Body2D_Id) -> Vec2 {
    i := dense_of(w, id);
    if i < 0 return .{};

    return w.vel[i];
}

// The body's angular velocity in radians per second.
body_angular_velocity :: (w: *World2D, id: Body2D_Id) -> float {
    i := dense_of(w, id);
    if i < 0 return 0;

    return w.ang_vel[i];
}

// What kind of body this is.
body_kind :: (w: *World2D, id: Body2D_Id) -> Body_Kind2D {
    i := dense_of(w, id);
    if i < 0 return .STATIC;

    return w.kind[i];
}

// The body's mass (zero for static and kinematic bodies).
body_mass :: (w: *World2D, id: Body2D_Id) -> float {
    i := dense_of(w, id);
    if i < 0 return 0;

    return w.mass[i];
}

// The value stored in `Body_Def2D.user_data`.
body_user_data :: (w: *World2D, id: Body2D_Id) -> u64 {
    i := dense_of(w, id);
    if i < 0 return 0;

    return w.user_data[i];
}

// Whether the body is awake (static bodies report false).
is_body_awake :: (w: *World2D, id: Body2D_Id) -> bool {
    i := dense_of(w, id);
    if i < 0 return false;

    return is_mover(w, i);
}

// The box around the body's shape right now.
body_aabb :: (w: *World2D, id: Body2D_Id) -> Aabb2 {
    i := dense_of(w, id);
    if i < 0 return .{};

    box := proxy_tight_aabb(w, i, 0);
    for c: 1..w.shape[i].proxy_count - 1 box = merge(box, proxy_tight_aabb(w, i, xx c));

    return box;
}

// A point given in the body's local frame (relative to its origin), in world coordinates.
body_world_point :: (w: *World2D, id: Body2D_Id, local: Vec2) -> Vec2 {
    i := dense_of(w, id);
    if i < 0 return local;

    return w.pos[i] + rot_apply(w.rot[i], local - w.local_center[i]);
}

// A world point in the body's local frame (relative to its origin).
body_local_point :: (w: *World2D, id: Body2D_Id, point: Vec2) -> Vec2 {
    i := dense_of(w, id);
    if i < 0 return point;

    return rot_apply_inv(w.rot[i], point - w.pos[i]) + w.local_center[i];
}

// Velocity of the body at a world point (its center's velocity plus the spin there).
body_velocity_at :: (w: *World2D, id: Body2D_Id, point: Vec2) -> Vec2 {
    i := dense_of(w, id);
    if i < 0 return .{};

    return w.vel[i] + cross_sv(w.ang_vel[i], point - w.pos[i]);
}

// Teleports the body's origin to `position` with `angle`, waking it. Contacts are re-evaluated on
// the next step. Velocity is kept.
set_body_transform :: (w: *World2D, id: Body2D_Id, position: Vec2, angle: float) {
    i := dense_of(w, id);
    if i < 0 return;

    q := rot2(angle);

    w.rot[i] = q;
    w.pos[i] = position + rot_apply(q, w.local_center[i]);
    wake_body(w, i);
    refresh_proxies(w, i, true);
}

// Sets the linear velocity of the body's center of mass and wakes the body.
set_body_velocity :: (w: *World2D, id: Body2D_Id, velocity: Vec2) {
    i := dense_of(w, id);
    if i < 0 return;

    w.vel[i] = velocity;
    wake_body(w, i);
}

// Sets the angular velocity and wakes the body.
set_body_angular_velocity :: (w: *World2D, id: Body2D_Id, angular_velocity: float) {
    i := dense_of(w, id);
    if i < 0 return;

    w.ang_vel[i] = angular_velocity;
    wake_body(w, i);
}

// Wakes the body (and everything that went to sleep with it), or puts the whole island it is in
// to sleep with `false`.
set_body_awake :: (w: *World2D, id: Body2D_Id, awake: bool) {
    i := dense_of(w, id);
    if i < 0 return;

    if awake {
        wake_body(w, i);
    } else if w.kind[i] == .DYNAMIC && is_awake(w, i) {
        w.flags[i] &= ~BODY_AWAKE;
        w.vel[i] = .{};
        w.ang_vel[i] = 0;
        w.sleep_island[i] = w.next_sleep_id;
        w.next_sleep_id += 1;
    }
}

// Applies a force in newtons at a world point for the next step only.
apply_force :: (w: *World2D, id: Body2D_Id, force: Vec2, point: Vec2) {
    i := dense_of(w, id);
    if i < 0 return;

    wake_body(w, i);
    w.force[i] = w.force[i] + force;
    w.torque[i] += det2(point - w.pos[i], force);
}

// Applies a force through the center of mass for the next step only.
apply_force_to_center :: (w: *World2D, id: Body2D_Id, force: Vec2) {
    i := dense_of(w, id);
    if i < 0 return;

    wake_body(w, i);
    w.force[i] = w.force[i] + force;
}

// Applies a torque for the next step only.
apply_torque :: (w: *World2D, id: Body2D_Id, torque: float) {
    i := dense_of(w, id);
    if i < 0 return;

    wake_body(w, i);
    w.torque[i] += torque;
}

// Changes the velocity at once, as if hit at a world point.
apply_impulse :: (w: *World2D, id: Body2D_Id, impulse: Vec2, point: Vec2) {
    i := dense_of(w, id);
    if i < 0 return;

    wake_body(w, i);
    w.vel[i] = w.vel[i] + impulse * w.inv_mass[i];
    w.ang_vel[i] += w.inv_inertia[i] * det2(point - w.pos[i], impulse);
}

// Changes the velocity at once through the center of mass.
apply_impulse_to_center :: (w: *World2D, id: Body2D_Id, impulse: Vec2) {
    i := dense_of(w, id);
    if i < 0 return;

    wake_body(w, i);
    w.vel[i] = w.vel[i] + impulse * w.inv_mass[i];
}

// Wakes every sleeping body.
wake_all :: (w: *World2D) {
    for i: 0..w.pos.count - 1 {
        if w.kind[i] != .STATIC && !is_awake(w, cast(s32) i) wake_body(w, cast(s32) i);
    }
}

// Changes gravity and wakes everything, since sleeping bodies would not feel it.
set_gravity :: (w: *World2D, gravity: Vec2) {
    w.settings.gravity = gravity;
    wake_all(w);
}

#scope_module

// Creates the broadphase proxies of body `i`, one per convex piece of its shape.
create_proxies :: (w: *World2D, i: s32) {
    count := 1;

    if w.shape[i].kind == .CHAIN {
        count = w.shape[i].chain_count - 1;
        if w.shape[i].loop count += 1;
    }

    prev: s32 = -1;

    for child: 0..count - 1 {
        tight := proxy_tight_aabb(w, i, cast(s32) child);

        id: s32;

        if w.free_proxies.count > 0 {
            id = w.free_proxies[w.free_proxies.count - 1];
            w.free_proxies.count -= 1;
        } else {
            id = cast(s32) w.proxies.count;
            push(*w.proxies, .{}, w.alloc);
        }

        fat := inflate(tight, w.settings.aabb_margin);

        w.proxies[id] = .{ fat, w.body_slot[i], cast(s32) child, -1 };
        insert(*w.tree, id, fat);

        if prev >= 0 w.proxies[prev].next = id;
        else w.shape[i].proxy_first = id;

        prev = id;
    }

    w.shape[i].proxy_count = cast(s32) count;
}

// Removes the broadphase proxies of body `i`.
destroy_proxies :: (w: *World2D, i: s32) {
    p := w.shape[i].proxy_first;
    while p >= 0 {
        next := w.proxies[p].next;

        delete(*w.tree, p);
        w.proxies[p] = .{};
        push(*w.free_proxies, p, w.alloc);
        p = next;
    }

    w.shape[i].proxy_first = -1;
    w.shape[i].proxy_count = 0;
}

// The tight box of convex piece `child` of body `i`'s shape.
proxy_tight_aabb :: (w: *World2D, i: s32, child: s32) -> Aabb2 {
    poly := shape_child_poly(w, i, child);

    return poly_aabb(*poly, body_xf(w, i));
}

// Convex piece `child` of body `i`'s shape in the body's center-of-mass frame.
shape_child_poly :: (w: *World2D, i: s32, child: s32) -> Poly2D {
    s := *w.shape[i];
    if s.kind != .CHAIN return s.poly;

    poly: Poly2D;
    poly.count = 2;
    next := child + 1;
    if next >= s.chain_count next -= s.chain_count;

    poly.v[0] = w.chain_points[s.chain_first + child];
    poly.v[1] = w.chain_points[s.chain_first + next];
    finish_poly(*poly);

    return poly;
}

// Refreshes the broadphase boxes of body `i` after it moved: a box is only touched when the
// shape left its fattened box (or `force` says to).
refresh_proxies :: (w: *World2D, i: s32, force: bool) {
    p := w.shape[i].proxy_first;
    while p >= 0 {
        tight := proxy_tight_aabb(w, i, w.proxies[p].child);
        if force || !contains(w.proxies[p].aabb, tight) {
            fat := inflate(tight, w.settings.aabb_margin);
            w.proxies[p].aabb = fat;
            move(*w.tree, p, fat);
        }

        p = w.proxies[p].next;
    }
}

// Wakes body `i` and every body that went to sleep in the same island.
wake_body :: (w: *World2D, i: s32) {
    if w.kind[i] == .STATIC || is_awake(w, i) return;

    id := w.sleep_island[i];

    for j: 0..w.pos.count - 1 {
        if !is_awake(w, cast(s32) j) && w.kind[j] != .STATIC && (w.sleep_island[j] == id || j == i) {
            w.flags[j] |= BODY_AWAKE;
            w.sleep_time[j] = 0;
            w.sleep_island[j] = -1;
        }
    }
}
