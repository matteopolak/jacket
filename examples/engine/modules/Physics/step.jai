// Stepping the world: forces, broadphase, narrowphase, islands, solving, integration, sleeping and
// events, in that order, once per fixed sub-step.

// Advances the simulation by `dt` seconds of real time as a number of fixed sub-steps of
// `settings.fixed_dt` (at most `settings.max_substeps`); what is left over is kept for the next call.
// Returns how many sub-steps ran. Counters of the work done are in `world.stats`; the events in
// `get_events`.
//
// ```jai
// world := create_world();
// defer close(world);
// for 0..59 step(world, 1.0 / 60);
// ```
step :: (world: *Physics_World, dt: float) -> int {
    world.stats = .{};
    world.allocs = 0;
    world.tree_allocations = 0;
    world.events.count = 0;
    world.accumulator += dt;

    count := 0;
    while world.accumulator >= world.settings.fixed_dt && count < world.settings.max_substeps {
        fixed_step(world);
        world.accumulator -= world.settings.fixed_dt;
        count += 1;
    }

    // Do not try to catch up on time the simulation could not afford.
    if world.accumulator >= world.settings.fixed_dt world.accumulator = 0;

    world.stats.substeps = cast(s32) count;
    world.stats.bodies = cast(s32) world.bodies.id.count;
    world.stats.allocations_this_step = world.allocs + world.tree_allocations;

    return count;
}

// The events (contacts and triggers) of the last `step`.
get_events :: (world: *Physics_World) -> [] Contact_Event {
    return world.events;
}

// How far into the next fixed step the world's clock is, as a fraction; render with
// `mix(previous, current, alpha)` to smooth motion between fixed steps.
get_interpolation_alpha :: (world: *Physics_World) -> float {
    return world.accumulator / world.settings.fixed_dt;
}

// Runs exactly one fixed sub-step. Networking uses it to re-simulate after a rollback.
step_once :: (world: *Physics_World) {
    world.stats = .{};
    world.allocs = 0;
    world.tree_allocations = 0;
    world.events.count = 0;
    fixed_step(world);
    world.stats.substeps = 1;
    world.stats.bodies = cast(s32) world.bodies.id.count;
    world.stats.allocations_this_step = world.allocs + world.tree_allocations;
}

#scope_module

// Whether a body moves this step on its own account: an awake dynamic body or a moving kinematic one.
is_active :: inline (s: *Body_Store, i: s32) -> bool {
    k := s.kind[i];
    if k == .DYNAMIC return (s.flags[i] & .ASLEEP) == 0;
    if k == .KINEMATIC return s.lin_vel[i] != Vec3.{} || s.ang_vel[i] != Vec3.{};
    return false;
}

// Sets an array's count to `n`, keeping memory when it fits and counting an allocation when not.
resize_scratch :: (array: *[..] $T, n: int, counter: *s32) {
    if n > array.allocated {
        array_reserve(array, max(max(n, array.allocated * 2), 64));
        counter.* += 1;
    }

    array.count = n;
}

// One fixed sub-step.
fixed_step :: (world: *Physics_World) {
    dt := world.settings.fixed_dt;

    world.step_count += 1;

    count_awake(world);
    find_pairs(world);
    run_narrowphase(world);
    match_manifolds(world);
    build_islands(world);
    solve_islands(world);
    integrate_positions(world, dt);
    update_sleep(world, dt);
    emit_events(world);

    world.allocs += world.tree_allocations;
    world.tree_allocations = 0;
}

// Counts the awake bodies and remembers where flagged bullets start the step.
count_awake :: (world: *Physics_World) {
    s := *world.bodies;
    n := s.id.count;

    resize_scratch(*world.ccd_start, n, *world.allocs);
    resize_scratch(*world.ccd_flag, n, *world.allocs);
    awake := 0;

    for i: 0..n - 1 {
        world.ccd_flag[i] = false;
        if !is_active(s, cast(s32) i) continue;

        awake += 1;

        if world.settings.ccd_enabled && s.kind[i] == .DYNAMIC && (s.flags[i] & .CCD) {
            world.ccd_flag[i] = true;
            world.ccd_start[i] = s.com[i];
        }
    }

    world.stats.bodies_awake = cast(s32) awake;
}

// Finds the body pairs whose boxes overlap, sorted by (lower slot, higher slot).
find_pairs :: (world: *Physics_World) {
    s := *world.bodies;
    margin := world.settings.contact_margin;

    world.pairs.count = 0;

    for i: 0..s.id.count - 1 {
        di := cast(s32) i;
        if !is_active(s, di) continue;

        slot_i := s.id[i].index;

        world.query_hits.count = 0;
        query_tree(world, s.fat[i]);
        world.stats.pairs_tested += cast(s32) world.query_hits.count - 1;

        for slot_j: world.query_hits {
            dj := world.slot_dense[slot_j];
            if dj == di continue;
            if is_active(s, dj) && cast(u32) slot_j < slot_i continue;

            if s.kind[i] != .DYNAMIC && s.kind[dj] != .DYNAMIC && (s.flags[i] | s.flags[dj]) & .SENSOR == 0 continue;
            if (s.layer[i] & s.mask[dj]) == 0 || (s.layer[dj] & s.mask[i]) == 0 continue;
            if (s.flags[i] & .SENSOR) && (s.flags[dj] & .SENSOR) continue;

            lo := min(slot_i, cast(u32) slot_j);
            hi := max(slot_i, cast(u32) slot_j);
            key := ((cast(u64) lo) << 32) | cast(u64) hi;

            if joint_blocks_pair(world, key) continue;

            // The tight boxes decide whether the narrowphase is worth running.
            if !overlaps(inflate(s.box[i], margin), s.box[dj]) continue;

            push(*world.pairs, key, *world.allocs);
        }
    }

    sort_u64(world.pairs);
    world.stats.pairs_overlapping = cast(s32) world.pairs.count;
}

// Runs the narrowphase on every pair into `world.new_manifolds`.
run_narrowphase :: (world: *Physics_World) {
    s := *world.bodies;

    world.new_manifolds.count = 0;

    for key: world.pairs {
        ba := cast(u32) (key >> 32);
        bb := cast(u32) (key & 0xFFFF_FFFF);
        da := world.slot_dense[ba];
        db := world.slot_dense[bb];

        a := Shape_Inst.{ get_shape(world, s.shape[da]), s.origin[da], s.rot[da] };
        b := Shape_Inst.{ get_shape(world, s.shape[db]), s.origin[db], s.rot[db] };
        sensor := ((s.flags[da] | s.flags[db]) & .SENSOR) != 0;

        start := world.new_manifolds.count;

        collide_shapes(world, a, 0, b, 0, ba, bb, sensor);

        // Several pieces of one pair come out in the order they were found; put them in key order.
        for k: start + 1..world.new_manifolds.count - 1 {
            m := world.new_manifolds[k];
            j := k - 1;

            while j >= start && manifold_less(*m, *world.new_manifolds[j]) {
                world.new_manifolds[j + 1] = world.new_manifolds[j];
                j -= 1;
            }

            world.new_manifolds[j + 1] = m;
        }
    }
}

// Merges the old and new manifold lists (both sorted): carries impulses over for matching ones,
// keeps those of bodies that did not move, and reports contacts that ended.
match_manifolds :: (world: *Physics_World) {
    s := *world.bodies;
    old := *world.manifolds;
    new := *world.new_manifolds;
    merged := *world.merged_manifolds;
    merged.count = 0;

    i := 0;
    j := 0;

    while i < old.count || j < new.count {
        cmp := 0;
        if i >= old.count cmp = 1;
        else if j >= new.count cmp = -1;
        else cmp = manifold_compare(*old.*[i], *new.*[j]);

        if cmp < 0 {
            m := *old.*[i];
            inactive := !is_active(s, world.slot_dense[m.a]) && !is_active(s, world.slot_dense[m.b]);

            if inactive {
                push(merged, m.*, *world.allocs);
            } else if m.flags & .TOUCHING {
                emit_manifold_event(world, m, ifx m.flags & .SENSOR then .TRIGGER_EXIT else .END, 0);
            }

            i += 1;
        } else if cmp > 0 {
            push(merged, new.*[j], *world.allocs);
            j += 1;
        } else {
            m := new.*[j];
            o := *old.*[i];

            if o.flags & .TOUCHING m.flags |= .WAS_TOUCHING;

            // Warm start: a point inherits the impulses of the old point with its feature id, or
            // failing that the nearest old point that has not been taken.
            taken: [4] bool;

            for pi: 0..m.count - 1 {
                found := -1;

                for qi: 0..o.count - 1 if !taken[qi] && o.points[qi].feature == m.points[pi].feature {
                    found = qi;
                    break;
                }

                if found < 0 {
                    best := 0.0009;

                    for qi: 0..o.count - 1 if !taken[qi] {
                        d := vlen2(o.points[qi].position - m.points[pi].position);
                        if d < best {
                            best = d;
                            found = qi;
                        }
                    }
                }

                if found >= 0 {
                    taken[found] = true;
                    m.points[pi].normal_impulse = o.points[found].normal_impulse;
                    m.points[pi].tangent_impulse = o.points[found].tangent_impulse;
                }
            }

            push(merged, m, *world.allocs);
            i += 1;
            j += 1;
        }
    }

    // The merged list becomes the manifold list; the old one is next step's scratch.
    tmp := world.manifolds;

    world.manifolds = world.merged_manifolds;
    world.merged_manifolds = tmp;
    world.stats.manifolds += cast(s32) world.manifolds.count;
}

// The root of the set holding `x`, halving the path as it goes.
find_root :: (parent: [] s32, x: s32) -> s32 {
    r := x;
    while parent[r] != r {
        parent[r] = parent[parent[r]];
        r = parent[r];
    }

    return r;
}

// Joins the sets of `a` and `b`; the lower index becomes the root, so the result is deterministic.
union_sets :: (parent: [] s32, a: s32, b: s32) {
    ra := find_root(parent, a);
    rb := find_root(parent, b);

    if ra == rb return;
    if ra < rb parent[rb] = ra;
    else parent[ra] = rb;
}

// Groups dynamic bodies into islands by their contacts and joints, wakes islands that must wake,
// and lays out the constraints island by island.
build_islands :: (world: *Physics_World) {
    s := *world.bodies;
    n := s.id.count;

    resize_scratch(*world.parent, n, *world.allocs);
    resize_scratch(*world.island_root, n, *world.allocs);

    for i: 0..n - 1 {
        world.parent[i] = cast(s32) i;
        world.island_root[i] = -1;
    }

    for *m: world.manifolds {
        if m.flags & .SENSOR || m.count == 0 continue;

        da := world.slot_dense[m.a];
        db := world.slot_dense[m.b];
        dyn_a := s.kind[da] == .DYNAMIC;
        dyn_b := s.kind[db] == .DYNAMIC;

        if dyn_a && dyn_b {
            union_sets(world.parent, da, db);
        } else if dyn_a && s.kind[db] == .KINEMATIC && is_active(s, db) {
            s.flags[da] |= .WAKE_REQUEST;
            s.sleep_timer[da] = 0;
        } else if dyn_b && s.kind[da] == .KINEMATIC && is_active(s, da) {
            s.flags[db] |= .WAKE_REQUEST;
            s.sleep_timer[db] = 0;
        }
    }

    for *j: world.joints {
        da := dense_index(world, j.a);
        db := dense_index(world, j.b);
        if s.kind[da] == .DYNAMIC && s.kind[db] == .DYNAMIC union_sets(world.parent, da, db);
    }

    // Number the islands in order of their lowest body.
    islands := 0;

    for i: 0..n - 1 {
        if s.kind[i] != .DYNAMIC {
            s.island[i] = -1;
            continue;
        }

        root := find_root(world.parent, cast(s32) i);
        if world.island_root[root] < 0 {
            world.island_root[root] = cast(s32) islands;
            islands += 1;
        }

        s.island[i] = world.island_root[root];
    }

    // There can never be more islands than bodies, so reserve for that and never grow again.
    resize_scratch(*world.island_awake, n, *world.allocs);
    resize_scratch(*world.island_wake, n, *world.allocs);
    resize_scratch(*world.island_sleepy, n, *world.allocs);
    resize_scratch(*world.island_contact_start, n + 1, *world.allocs);
    resize_scratch(*world.island_joint_start, n + 1, *world.allocs);
    resize_scratch(*world.island_cursor, n + 1, *world.allocs);
    world.island_awake.count = islands;
    world.island_wake.count = islands;
    world.island_sleepy.count = islands;

    for k: 0..islands - 1 {
        world.island_awake[k] = false;
        world.island_wake[k] = false;
        world.island_sleepy[k] = false;
    }

    // An island with a sleeping body and an awake one, or a wake request, wakes entirely.
    for i: 0..n - 1 {
        isl := s.island[i];
        if isl < 0 continue;

        if s.flags[i] & .ASLEEP world.island_sleepy[isl] = true;
        else world.island_awake[isl] = true;
        if s.flags[i] & .WAKE_REQUEST world.island_wake[isl] = true;
    }

    for i: 0..n - 1 {
        isl := s.island[i];
        if isl < 0 continue;

        if world.island_wake[isl] || (world.island_awake[isl] && world.island_sleepy[isl]) {
            if s.flags[i] & .ASLEEP s.sleep_timer[i] = 0;
            s.flags[i] &= ~ .ASLEEP;
        }

        s.flags[i] &= ~ .WAKE_REQUEST;
    }

    for k: 0..islands - 1 world.island_awake[k] = world.island_awake[k] || world.island_wake[k];

    // Count constraints per island, lay them out, then fill them in manifold order.
    world.island_contact_start.count = islands + 1;
    world.island_joint_start.count = islands + 1;
    world.island_cursor.count = islands + 1;

    for k: 0..islands {
        world.island_contact_start[k] = 0;
        world.island_joint_start[k] = 0;
    }

    for *m: world.manifolds {
        isl := manifold_island(world, m);
        if isl >= 0 world.island_contact_start[isl + 1] += m.count;
    }

    for *j: world.joints {
        isl := joint_island(world, j);
        if isl >= 0 world.island_joint_start[isl + 1] += 1;
    }

    for k: 0..islands - 1 {
        world.island_contact_start[k + 1] += world.island_contact_start[k];
        world.island_joint_start[k + 1] += world.island_joint_start[k];
    }

    total_contacts := world.island_contact_start[islands];
    total_joints := world.island_joint_start[islands];

    resize_scratch(*world.contact_cons, total_contacts, *world.allocs);
    resize_scratch(*world.joint_order, total_joints, *world.allocs);
    resize_scratch(*world.rows, world.joints.count * JOINT_MAX_ROWS, *world.allocs);

    // Awake bodies by island, in dense order.
    resize_scratch(*world.island_body_start, n + 1, *world.allocs);
    resize_scratch(*world.island_bodies, n, *world.allocs);
    world.island_body_start.count = islands + 1;
    for k: 0..islands world.island_body_start[k] = 0;

    for i: 0..n - 1 {
        isl := s.island[i];
        if isl >= 0 && world.island_awake[isl] world.island_body_start[isl + 1] += 1;
    }

    for k: 0..islands - 1 world.island_body_start[k + 1] += world.island_body_start[k];

    memcpy(world.island_cursor.data, world.island_body_start.data, islands * size_of(s32));

    for i: 0..n - 1 {
        isl := s.island[i];
        if isl < 0 || !world.island_awake[isl] continue;
        world.island_bodies[world.island_cursor[isl]] = cast(s32) i;
        world.island_cursor[isl] += 1;
    }

    memcpy(world.island_cursor.data, world.island_contact_start.data, islands * size_of(s32));

    for *m, mi: world.manifolds {
        isl := manifold_island(world, m);
        if isl < 0 continue;

        da := world.slot_dense[m.a];
        db := world.slot_dense[m.b];

        for pi: 0..m.count - 1 {
            c := *world.contact_cons[world.island_cursor[isl]];

            world.island_cursor[isl] += 1;
            c.ia = da;
            c.ib = db;
            c.manifold = cast(s32) mi;
            c.point = cast(s32) pi;
        }

        world.stats.contacts += m.count;
    }

    memcpy(world.island_cursor.data, world.island_joint_start.data, islands * size_of(s32));

    for *j, ji: world.joints {
        isl := joint_island(world, j);
        if isl < 0 continue;
        world.joint_order[world.island_cursor[isl]] = cast(s32) ji;
        world.island_cursor[isl] += 1;
    }

    active := 0;
    for k: 0..islands - 1 if world.island_awake[k] active += 1;

    world.stats.islands = cast(s32) islands;
    world.stats.islands_awake = cast(s32) active;
}

// The island whose solver owns manifold `m`, or -1 if it is not solved (sensor, asleep, no dynamic body).
manifold_island :: (world: *Physics_World, m: *Manifold) -> s32 {
    if m.flags & .SENSOR || m.count == 0 return -1;

    s := *world.bodies;
    da := world.slot_dense[m.a];
    db := world.slot_dense[m.b];
    isl: s32 = -1;

    if s.kind[da] == .DYNAMIC isl = s.island[da];
    else if s.kind[db] == .DYNAMIC isl = s.island[db];

    if isl < 0 || !world.island_awake[isl] return -1;

    return isl;
}

// The island whose solver owns joint `j`, or -1.
joint_island :: (world: *Physics_World, j: *Joint) -> s32 {
    s := *world.bodies;
    da := dense_index(world, j.a);
    db := dense_index(world, j.b);
    isl: s32 = -1;

    if s.kind[da] == .DYNAMIC isl = s.island[da];
    else if s.kind[db] == .DYNAMIC isl = s.island[db];

    if isl < 0 || !world.island_awake[isl] return -1;

    return isl;
}

// Solves every awake island, through `settings.parallel_for` if one is set.
solve_islands :: (world: *Physics_World) {
    count := world.island_awake.count;
    if count == 0 return;

    active := 0;
    for a: world.island_awake if a active += 1;

    world.stats.solver_iterations += cast(s32) active * max(world.settings.solver_substeps, 1) * (world.settings.velocity_iterations + world.settings.relax_iterations);

    if world.settings.parallel_for && count > 1 {
        world.settings.parallel_for(count, world, solve_island);
    } else {
        for i: 0..count - 1 if world.island_awake[i] solve_island(i, world);
    }
}

// Moves kinematic bodies, sweeps fast bullets back from what they passed through, and keeps the
// broadphase boxes current. (Dynamic bodies were moved by the solver.)
integrate_positions :: (world: *Physics_World, dt: float) {
    s := *world.bodies;
    st := *world.settings;
    n := s.id.count;

    for i: 0..n - 1 {
        if s.kind[i] != .KINEMATIC || !is_active(s, cast(s32) i) continue;
        s.com[i] += s.lin_vel[i] * dt;
        s.rot[i] = quat_integrate(s.rot[i], s.ang_vel[i], dt);
    }

    for i: 0..n - 1 {
        if !world.ccd_flag[i] continue;

        disp := s.com[i] - world.ccd_start[i];
        length := vlen(disp);
        shape := get_shape(world, s.shape[i]);
        e := shape.bounds.max - shape.bounds.min;
        thin := min(e.x, min(e.y, e.z)) * 0.5;

        if length <= st.ccd_min_travel * thin continue;

        world.stats.ccd_sweeps += 1;
        hit := ccd_sweep(world, cast(s32) i, world.ccd_start[i], disp);

        if hit.hit {
            skin := min(0.0005, hit.distance);
            s.com[i] = world.ccd_start[i] + disp * ((hit.distance - skin) / length);
        }
    }

    for i: 0..n - 1 {
        if s.kind[i] == .STATIC || (s.kind[i] == .DYNAMIC && s.flags[i] & .ASLEEP) continue;

        update_body_boxes(world, cast(s32) i, true);

        if !contains(s.fat[i], s.box[i]) {
            s.fat[i] = inflate(s.box[i], st.fat_aabb_margin);
            move(*world.tree, cast(s32) s.id[i].index, s.fat[i]);
        }
    }
}

// Counts how long each body has been calm and puts calm islands to sleep.
update_sleep :: (world: *Physics_World, dt: float) {
    s := *world.bodies;
    st := *world.settings;
    islands := world.island_awake.count;

    if islands == 0 return;

    lin2 := st.sleep_linear_threshold * st.sleep_linear_threshold;
    ang2 := st.sleep_angular_threshold * st.sleep_angular_threshold;

    for i: 0..s.id.count - 1 {
        if s.kind[i] != .DYNAMIC || (s.flags[i] & .ASLEEP) continue;

        calm := st.sleeping_enabled && (s.flags[i] & .ALLOW_SLEEP) && vlen2(s.lin_vel[i]) < lin2 && vlen2(s.ang_vel[i]) < ang2;
        if calm s.sleep_timer[i] += dt;
        else s.sleep_timer[i] = 0;
    }

    // An island sleeps when its least rested body has rested long enough.
    memcpy(world.island_sleepy.data, world.island_awake.data, islands * size_of(bool));

    for i: 0..s.id.count - 1 {
        isl := s.island[i];
        if isl < 0 || !world.island_awake[isl] continue;
        if s.sleep_timer[i] < st.sleep_time world.island_sleepy[isl] = false;
    }

    for i: 0..s.id.count - 1 {
        isl := s.island[i];
        if isl < 0 || !world.island_sleepy[isl] continue;

        s.flags[i] |= .ASLEEP;
        s.lin_vel[i] = .{};
        s.ang_vel[i] = .{};
    }
}

// Reports touching contacts that began or stayed, and triggers that were entered.
emit_events :: (world: *Physics_World) {
    s := *world.bodies;

    for *m: world.manifolds {
        touching := false;
        for i: 0..m.count - 1 if m.points[i].separation <= TOUCH_DISTANCE touching = true;

        was := (m.flags & .WAS_TOUCHING) != 0;
        impulse := 0.0;

        for i: 0..m.count - 1 impulse += m.points[i].normal_impulse;

        sensor := (m.flags & .SENSOR) != 0;

        if touching && !was {
            emit_manifold_event(world, m, ifx sensor then .TRIGGER_ENTER else .BEGIN, impulse);
        } else if touching && was && world.settings.report_stay_events && !sensor {
            da := world.slot_dense[m.a];
            db := world.slot_dense[m.b];
            if is_active(s, da) || is_active(s, db) emit_manifold_event(world, m, .STAY, impulse);
        } else if !touching && was {
            emit_manifold_event(world, m, ifx sensor then .TRIGGER_EXIT else .END, impulse);
        }

        if touching m.flags |= .TOUCHING | .WAS_TOUCHING;
        else m.flags &= ~(Manifold_Flags.TOUCHING | .WAS_TOUCHING);
    }
}

// Adds an event for manifold `m`.
emit_manifold_event :: (world: *Physics_World, m: *Manifold, kind: Contact_Event_Kind, impulse: float) {
    e: Contact_Event;
    e.kind = kind;
    e.a = .{ m.a, world.slot_generation[m.a] };
    e.b = .{ m.b, world.slot_generation[m.b] };
    e.normal = m.normal;
    e.impulse = impulse;
    if m.count > 0 e.point = m.points[0].position;

    push(*world.events, e, *world.allocs);
}

// The END event of a manifold whose body is going away.
emit_manifold_end :: (world: *Physics_World, m: *Manifold) {
    emit_manifold_event(world, m, ifx m.flags & .SENSOR then .TRIGGER_EXIT else .END, 0);
}
