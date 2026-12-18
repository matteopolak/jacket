// Saving and restoring the whole simulation (for rollback netcode and replays), a hash of it for
// desync checks, and debug drawing.
//
// A saved state holds everything the next step depends on: bodies, shapes, joints, contacts with
// their warm-start impulses and the broadphase boxes. Loading it and stepping gives the same
// bits as stepping the world that was saved. The tree's internal shape is not saved: it is
// rebuilt on load, and no result depends on it.

#scope_export

// A saved world state. Free it with [free_state]; saving again reuses its memory.
State2D :: struct {
    bytes: [..] u8;
}

// Copies the world's simulation state into `state`.
//
// ```jai
// world := create_world();
// defer close_world(world);
// add_body(world, .{ position = Vec2.{ 0, 3 } }, circle_shape(0.5));
// saved: State2D;
// defer free_state(*saved);
// save_state(world, *saved);
// h := state_hash(world);
// step(world);
// load_state(world, *saved);
// assert(state_hash(world) == h);
// ```
save_state :: (w: *World2D, state: *State2D) {
    buf := *state.bytes;
    buf.count = 0;

    put_value(buf, w.next_sleep_id);
    put_value(buf, w.accumulator);
    put_array(buf, w.slot_dense);
    put_array(buf, w.slot_gen);
    put_array(buf, w.free_slots);
    put_array(buf, w.body_slot);
    put_array(buf, w.pos);
    put_array(buf, w.rot);
    put_array(buf, w.vel);
    put_array(buf, w.ang_vel);
    put_array(buf, w.force);
    put_array(buf, w.torque);
    put_array(buf, w.mass);
    put_array(buf, w.inv_mass);
    put_array(buf, w.inv_inertia);
    put_array(buf, w.lin_damp);
    put_array(buf, w.ang_damp);
    put_array(buf, w.grav_scale);
    put_array(buf, w.local_center);
    put_array(buf, w.kind);
    put_array(buf, w.flags);
    put_array(buf, w.sleep_time);
    put_array(buf, w.sleep_island);
    put_array(buf, w.user_data);
    put_array(buf, w.shape);
    put_array(buf, w.chain_points);
    put_array(buf, w.proxies);
    put_array(buf, w.free_proxies);
    put_array(buf, w.contacts);
    put_array(buf, w.joints);
    put_array(buf, w.free_joints);
}

// Restores a state saved from this world (or one built the same way). Events are cleared.
load_state :: (w: *World2D, state: *State2D) {
    at := 0;
    data := state.bytes.data;

    get_value(data, *at, *w.next_sleep_id);
    get_value(data, *at, *w.accumulator);
    get_array(w, data, *at, *w.slot_dense);
    get_array(w, data, *at, *w.slot_gen);
    get_array(w, data, *at, *w.free_slots);
    get_array(w, data, *at, *w.body_slot);
    get_array(w, data, *at, *w.pos);
    get_array(w, data, *at, *w.rot);
    get_array(w, data, *at, *w.vel);
    get_array(w, data, *at, *w.ang_vel);
    get_array(w, data, *at, *w.force);
    get_array(w, data, *at, *w.torque);
    get_array(w, data, *at, *w.mass);
    get_array(w, data, *at, *w.inv_mass);
    get_array(w, data, *at, *w.inv_inertia);
    get_array(w, data, *at, *w.lin_damp);
    get_array(w, data, *at, *w.ang_damp);
    get_array(w, data, *at, *w.grav_scale);
    get_array(w, data, *at, *w.local_center);
    get_array(w, data, *at, *w.kind);
    get_array(w, data, *at, *w.flags);
    get_array(w, data, *at, *w.sleep_time);
    get_array(w, data, *at, *w.sleep_island);
    get_array(w, data, *at, *w.user_data);
    get_array(w, data, *at, *w.shape);
    get_array(w, data, *at, *w.chain_points);
    get_array(w, data, *at, *w.proxies);
    get_array(w, data, *at, *w.free_proxies);
    get_array(w, data, *at, *w.contacts);
    get_array(w, data, *at, *w.joints);
    get_array(w, data, *at, *w.free_joints);

    // The broadphase tree is rebuilt from the saved boxes.
    items: [..] Bvh_Item(2, float32, s32);
    items.allocator = temp;

    for *p, id: w.proxies {
        if p.slot >= 0 array_add(*items, .{ cast(s32) id, p.aabb });
    }

    build(*w.tree, items, allocator = w.alloc);

    w.events.count = 0;
}

// Frees a saved state.
free_state :: (state: *State2D) {
    array_free(state.bytes);
    state.* = .{};
}

// A 64-bit hash of everything that decides the simulation's future: bodies' poses and
// velocities, sleep timers, contacts' impulses and joints' impulses. Equal worlds hash equal;
// two runs that diverge by one bit hash differently. Use it to check determinism, replays and
// that two peers agree.
//
// ```jai
// a := create_world();
// b := create_world();
// defer {
//     close_world(a);
//     close_world(b);
// }
// for 0..1 {
//     w := ifx it == 0 then a else b;
//     add_body(w, .{ position = Vec2.{ 0, 3 } }, circle_shape(0.5));
//     for 0..29 step(w);
// }
// assert(state_hash(a) == state_hash(b));
// ```
state_hash :: (w: *World2D) -> u64 {
    h: u64 = 0xcbf29ce484222325;
    h = mix_hash(h, cast(u64) w.pos.count);

    for i: 0..w.pos.count - 1 {
        h = mix_hash(h, cast(u64) w.body_slot[i]);
        h = mix_hash(h, cast(u64) w.slot_gen[w.body_slot[i]]);
        h = mix_hash(h, cast(u64) w.kind[i]);
        h = mix_hash(h, cast(u64) w.flags[i]);
        h = mix_float(h, w.pos[i].x);
        h = mix_float(h, w.pos[i].y);
        h = mix_float(h, w.rot[i].c);
        h = mix_float(h, w.rot[i].s);
        h = mix_float(h, w.vel[i].x);
        h = mix_float(h, w.vel[i].y);
        h = mix_float(h, w.ang_vel[i]);
        h = mix_float(h, w.sleep_time[i]);
    }

    for *c: w.contacts {
        h = mix_hash(h, c.key);
        h = mix_hash(h, cast(u64) c.flags);
        h = mix_hash(h, cast(u64) c.manifold.count);

        for k: 0..c.manifold.count - 1 {
            h = mix_float(h, c.manifold.points[k].normal_impulse);
            h = mix_float(h, c.manifold.points[k].tangent_impulse);
        }
    }

    for *j: w.joints {
        if !j.alive continue;

        h = mix_float(h, j.linear_impulse.x);
        h = mix_float(h, j.linear_impulse.y);
        h = mix_float(h, j.angular_impulse);
        h = mix_float(h, j.motor_impulse);
        h = mix_float(h, j.lower_impulse);
        h = mix_float(h, j.upper_impulse);
        h = mix_float(h, j.axial_impulse);
    }

    return h;
}

// One line of debug output: a segment in world space with a color.
Debug_Line2D :: struct {
    a: Vec2;
    b: Vec2;
    color: Color;
}

// What [debug_draw] should draw.
Debug_Flags2D :: enum_flags u32 {
    SHAPES;
    AABBS;
    CENTERS;
    CONTACTS;
    JOINTS;
    TREE;
    SLEEPING;
}

// Appends line segments showing the world to `lines`: shape outlines (colored by kind and
// whether the body sleeps), broadphase boxes, centers of mass, contact points with their
// normals, joints, and the broadphase tree.
debug_draw :: (w: *World2D, lines: *[..] Debug_Line2D, flags: Debug_Flags2D = .SHAPES | .CONTACTS | .JOINTS) {
    if (flags & .SHAPES) != 0 {
        for i: 0..w.pos.count - 1 {
            color := body_color(w, cast(s32) i, (flags & .SLEEPING) != 0);
            xf := body_xf(w, cast(s32) i);
            s := *w.shape[i];

            for c: 0..max(s.proxy_count, 1) - 1 {
                poly := shape_child_poly(w, cast(s32) i, xx c);
                draw_poly(lines, *poly, xf, color);
            }
        }
    }

    if (flags & .AABBS) != 0 {
        for *p: w.proxies {
            if p.slot >= 0 draw_box(lines, p.aabb, .{ 0.9, 0.3, 0.9, 1 });
        }
    }

    if (flags & .TREE) != 0 {
        draw_node :: (box: Aabb2, leaf: bool, data: *void) {
            if !leaf draw_box(cast(*[..] Debug_Line2D) data, box, .{ 0.2, 0.7, 0.8, 1 });
        }

        visit_boxes(*w.tree, draw_node, lines);
    }

    if (flags & .CENTERS) != 0 {
        for w.pos {
            p := it;
            array_add(lines, .{ p - Vec2.{ 0.05, 0 }, p + Vec2.{ 0.05, 0 }, .{ 1, 1, 0, 1 } });
            array_add(lines, .{ p - Vec2.{ 0, 0.05 }, p + Vec2.{ 0, 0.05 }, .{ 1, 1, 0, 1 } });
        }
    }

    if (flags & .CONTACTS) != 0 {
        for *c: w.contacts {
            if (c.flags & CONTACT_TOUCHING) == 0 continue;

            for k: 0..c.manifold.count - 1 {
                mp := c.manifold.points[k];
                color := ifx mp.separation > 0 then Color.{ 1, 0.9, 0.2, 1 } else .{ 1, 0.2, 0.2, 1 };

                array_add(lines, .{ mp.point - Vec2.{ 0.03, 0 }, mp.point + Vec2.{ 0.03, 0 }, color });
                array_add(lines, .{ mp.point - Vec2.{ 0, 0.03 }, mp.point + Vec2.{ 0, 0.03 }, color });
                array_add(lines, .{ mp.point, mp.point + c.manifold.normal * 0.3, .{ 0.4, 0.9, 0.4, 1 } });
            }
        }
    }

    if (flags & .JOINTS) != 0 {
        for *j: w.joints {
            if !j.alive continue;

            ia := joint_dense(w, j.slot_a);
            ib := joint_dense(w, j.slot_b);

            if ib < 0 continue;

            pb := w.pos[ib] + rot_apply(w.rot[ib], j.def.local_anchor_b - w.local_center[ib]);
            pa := j.def.target;

            if ia >= 0 pa = w.pos[ia] + rot_apply(w.rot[ia], j.def.local_anchor_a - w.local_center[ia]);

            array_add(lines, .{ pa, pb, .{ 0.5, 0.8, 1, 1 } });
        }
    }
}

#scope_module

body_color :: (w: *World2D, i: s32, show_sleep: bool) -> Color {
    if w.shape[i].sensor return .{ 1, 1, 0.3, 1 };
    if w.kind[i] == .STATIC return .{ 0.5, 0.9, 0.5, 1 };
    if w.kind[i] == .KINEMATIC return .{ 0.5, 0.5, 0.9, 1 };
    if show_sleep && !is_awake(w, i) return .{ 0.6, 0.6, 0.6, 1 };

    return .{ 0.9, 0.7, 0.7, 1 };
}

draw_box :: (lines: *[..] Debug_Line2D, box: Aabb2, color: Color) {
    a := box.min;
    c := box.max;
    b := Vec2.{ c.x, a.y };
    d := Vec2.{ a.x, c.y };

    array_add(lines, .{ a, b, color });
    array_add(lines, .{ b, c, color });
    array_add(lines, .{ c, d, color });
    array_add(lines, .{ d, a, color });
}

// Outlines a rounded polygon: its edges, offset by the radius, joined by arcs at the corners.
draw_poly :: (lines: *[..] Debug_Line2D, poly: *Poly2D, xf: Xf2D, color: Color) {
    n := poly.count;
    r := poly.radius;

    if r == 0 {
        if n == 2 {
            array_add(lines, .{ xf_apply(xf, poly.v[0]), xf_apply(xf, poly.v[1]), color });
        } else {
            for i: 0..n - 1 {
                j := ifx i + 1 < n then i + 1 else 0;
                array_add(lines, .{ xf_apply(xf, poly.v[i]), xf_apply(xf, poly.v[j]), color });
            }
        }

        return;
    }

    SEGMENTS :: 12;

    if n == 1 {
        c := xf_apply(xf, poly.v[0]);
        prev := c + Vec2.{ r, 0 };

        for k: 1..SEGMENTS * 2 {
            s, co := dsincos(cast(float) k * (TAU / (SEGMENTS * 2)));
            p := c + Vec2.{ co * r, s * r };
            array_add(lines, .{ prev, p, color });
            prev = p;
        }

        array_add(lines, .{ c, c + rot_apply(xf.q, .{ r, 0 }), color });

        return;
    }

    // Capsule: two half circles and two sides.
    a := poly.v[0];
    b := poly.v[1];
    axis := unit2(b - a);
    side := perp_right(axis) * r;

    array_add(lines, .{ xf_apply(xf, a + side), xf_apply(xf, b + side), color });
    array_add(lines, .{ xf_apply(xf, a - side), xf_apply(xf, b - side), color });

    for cap: 0..1 {
        center := ifx cap == 0 then b else a;
        start := ifx cap == 0 then side else -side;
        prev := start;

        for k: 1..SEGMENTS {
            ang := cast(float) k * (PI / SEGMENTS);
            s, co := dsincos(ang);
            // Turn `start` through half a circle counter-clockwise.
            p := Vec2.{ start.x * co - start.y * s, start.x * s + start.y * co };

            array_add(lines, .{ xf_apply(xf, center + prev), xf_apply(xf, center + p), color });
            prev = p;
        }
    }
}

// Byte-level helpers for saving state.
put_value :: (buf: *[..] u8, value: $T) {
    v := value;
    put_bytes(buf, cast(*u8) *v, size_of(T));
}

put_bytes :: (buf: *[..] u8, data: *u8, size: s64) {
    array_reserve(buf, buf.count + size);
    memcpy(buf.data + buf.count, data, size);
    buf.count += size;
}

put_array :: (buf: *[..] u8, arr: [] $T) {
    put_value(buf, cast(s64) arr.count);
    if arr.count > 0 put_bytes(buf, cast(*u8) arr.data, arr.count * size_of(T));
}

get_value :: (data: *u8, at: *s64, value: *$T) {
    memcpy(cast(*u8) value, data + at.*, size_of(T));
    at.* += size_of(T);
}

get_array :: (w: *World2D, data: *u8, at: *s64, arr: *[..] $T) {
    count: s64;

    get_value(data, at, *count);
    set_count(arr, count, w.alloc);
    if count > 0 memcpy(cast(*u8) arr.data, data + at.*, count * size_of(T));

    at.* += count * size_of(T);
}

mix_hash :: (h: u64, v: u64) -> u64 {
    x := (h ^ v) * 0x9E3779B97F4A7C15;
    x ^= x >> 32;

    return x * 0xD6E8FEB86659FD93;
}

mix_float :: (h: u64, f: float) -> u64 {
    v := f;

    return mix_hash(h, cast(u64) (cast(*u32) *v).*);
}
