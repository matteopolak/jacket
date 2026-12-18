// Stepping the world: broadphase pairs, contact updates and events, islands, the solver, continuous
// collision, broadphase refresh and sleeping. One step runs these phases in a fixed order, and each
// phase visits things in dense or key order, so a step is reproducible bit for bit.

#scope_export

// Advances the world by `dt` seconds (the settings' `fixed_dt` when `dt` is zero), using
// `settings.sub_steps` solver sub-steps. Clears `world.events` first. For a fixed time step,
// always pass the same `dt`: determinism relies on it.
//
// ```jai
// world := create_world();
// defer close_world(world);
// ball := add_body(world, .{ position = Vec2.{ 0, 10 } }, circle_shape(0.5));
// for 0..59 step(world);
// assert(body_position(world, ball).y < 10);
// ```
step :: (w: *World2D, dt: float = 0) {
    w.events.count = 0;
    step_once(w, ifx dt > 0 then dt else w.settings.fixed_dt);
}

// Runs as many fixed steps as `frame_dt` seconds of real time call for (at most
// `settings.max_steps_per_update`), keeping the remainder for the next call. Returns the number of
// steps taken; `world.events` holds the events of all of them. The simulation itself only ever
// sees `fixed_dt`, so it does not depend on the frame rate.
//
// ```jai
// world := create_world();
// defer close_world(world);
// steps := update(world, 0.0501);
// assert(steps == 3);
// ```
update :: (w: *World2D, frame_dt: float) -> int {
    w.events.count = 0;
    w.accumulator += frame_dt;
    dt := w.settings.fixed_dt;

    steps := 0;

    while w.accumulator >= dt * 0.999 && steps < w.settings.max_steps_per_update {
        step_once(w, dt);
        w.accumulator -= dt;
        steps += 1;
    }

    if steps == w.settings.max_steps_per_update w.accumulator = 0;

    return steps;
}

// How many islands the last step solved: groups of awake dynamic bodies tied together by touching
// contacts and joints. Islands are independent, which is what lets the solver run them in
// parallel (see `Settings2D.parallel_for`).
island_count :: (w: *World2D) -> int {
    return w.islands.count;
}

// Appends the bodies of island `index` of the last step, in dense order.
island_bodies :: (w: *World2D, index: int, out: *[..] Body2D_Id) {
    if index < 0 || index >= w.islands.count return;

    isl := w.islands[index];
    for k: 0..isl.body_count - 1 {
        array_add(out, slot_id(w, w.body_slot[w.island_bodies[isl.body_begin + k]]));
    }
}

// The broadphase pairs of fat boxes the next step would hand to the narrowphase, as sorted
// `(proxy_a << 32) | proxy_b` keys. This is the function the step itself uses; it is exposed for
// tests and tools.
broadphase_pairs :: (w: *World2D, out: *[..] u64) {
    collect_pairs(w);
    out.count = 0;
    for w.pair_keys array_add(out, it);
}

// The same set of pairs as [broadphase_pairs], found by testing every proxy against every other.
// Quadratic: for tests that check the tree.
broadphase_pairs_brute_force :: (w: *World2D, out: *[..] u64) {
    out.count = 0;
    n := w.proxies.count;
    for p: 0..n - 1 {
        if w.proxies[p].slot < 0 continue;

        for q: p + 1..n - 1 {
            if w.proxies[q].slot < 0 continue;
            if !overlaps(w.proxies[p].aabb, w.proxies[q].aabb) continue;

            i := w.slot_dense[w.proxies[p].slot];
            j := w.slot_dense[w.proxies[q].slot];

            if i == j continue;
            if !is_mover(w, i) && !is_mover(w, j) continue;
            if !pair_allowed(w, i, j) continue;

            array_add(out, (cast(u64) p << 32) | cast(u64) q);
        }
    }
}

#scope_module

PAIR_CHUNK :: 64;

step_once :: (w: *World2D, dt: float) {
    calls_before := w.counter.calls;
    steps := w.stats.steps + 1;

    w.stats = .{};
    w.stats.steps = steps;
    w.step_dt = dt;

    update_pairs(w);
    update_contacts(w);
    build_islands(w);

    n := w.pos.count;

    set_count(*w.pos_start, n, w.alloc);
    set_count(*w.rot_start, n, w.alloc);

    for 0..n - 1 {
        w.pos_start[it] = w.pos[it];
        w.rot_start[it] = w.rot[it];
    }

    pf := w.settings.parallel_for;
    if pf != null && w.islands.count > 1 {
        pf(w.islands.count, w, solve_island_work);
    } else {
        for 0..w.islands.count - 1 solve_island(w, it);
    }

    integrate_kinematic_bodies(w, dt);
    solve_continuous(w);
    refresh_movers(w);
    update_sleep(w, dt);

    for 0..n - 1 {
        w.force[it] = .{};
        w.torque[it] = 0;
    }

    w.stats.bodies = n;
    w.stats.proxies = w.tree.items.count;
    w.stats.joints = count_joints(w);
    w.stats.contacts = w.contacts.count;
    w.stats.allocations = w.counter.calls - calls_before;
}

solve_island_work :: (index: int, data: *void) {
    solve_island(cast(*World2D) data, index);
}

count_joints :: (w: *World2D) -> s64 {
    n: s64;
    for w.joints if it.alive n += 1;

    return n;
}

// Whether two bodies may collide: kinds, layers, sensors and joints permitting.
pair_allowed :: (w: *World2D, i: s32, j: s32) -> bool {
    if w.kind[i] != .DYNAMIC && w.kind[j] != .DYNAMIC return false;

    si := *w.shape[i];
    sj := *w.shape[j];

    if si.sensor && sj.sensor return false;
    if (si.layer & sj.mask) == 0 || (sj.layer & si.mask) == 0 return false;

    if w.joints.count > 0 {
        slot_i := w.body_slot[i];
        slot_j := w.body_slot[j];

        for joint: w.joints {
            if !joint.alive || joint.def.collide_connected continue;
            forward := joint.slot_a == slot_i && joint.slot_b == slot_j;
            backward := joint.slot_a == slot_j && joint.slot_b == slot_i;
            if forward || backward return false;
        }
    }

    return true;
}

// Queries the tree for every awake moving proxy and collects the pairs, sorted. A pair of two
// moving bodies is reported by the lower proxy id only.
collect_pairs :: (w: *World2D) {
    w.pair_keys.count = 0;
    for i: 0..w.pos.count - 1 {
        if !is_mover(w, cast(s32) i) continue;

        p := w.shape[i].proxy_first;
        while p >= 0 {
            query_tree(w, w.proxies[p].aabb);
            w.stats.pairs_tested += w.query_buf.count - 1;

            for q: w.query_buf {
                if q == p continue;

                j := w.slot_dense[w.proxies[q].slot];
                if j == i continue;
                if is_mover(w, j) && q < p continue;
                if !pair_allowed(w, cast(s32) i, j) continue;

                lo := min(p, q);
                hi := max(p, q);

                push(*w.pair_keys, ((cast(u64) lo) << 32) | cast(u64) hi, w.alloc);
            }

            p = w.proxies[p].next;
        }
    }

    sort_keys(w, *w.pair_keys);
}

// Bottom-up merge sort of 64-bit keys, using the world's scratch buffer.
sort_keys :: (w: *World2D, keys: *[..] u64) {
    n := keys.count;
    if n < 2 return;

    set_count(*w.sort_scratch, n, w.alloc);
    src := keys.data;
    dst := w.sort_scratch.data;
    width := 1;

    while width < n {
        i := 0;
        while i < n {
            mid := min(i + width, n);
            hi := min(i + 2 * width, n);
            a := i;
            b := mid;
            k := i;

            while a < mid && b < hi {
                if src[b] < src[a] {
                    dst[k] = src[b];
                    b += 1;
                } else {
                    dst[k] = src[a];
                    a += 1;
                }

                k += 1;
            }

            while a < mid {
                dst[k] = src[a];
                a += 1;
                k += 1;
            }

            while b < hi {
                dst[k] = src[b];
                b += 1;
                k += 1;
            }

            i += 2 * width;
        }

        tmp := src;

        src = dst;
        dst = tmp;
        width *= 2;
    }

    if src != keys.data {
        for 0..n - 1 keys.*[it] = src[it];
    }
}

// Finds this step's pairs and reconciles them with the existing contacts (which carry the
// warm-start impulses): new pairs get a fresh contact, vanished pairs lose theirs.
update_pairs :: (w: *World2D) {
    collect_pairs(w);
    w.stats.pairs_found = w.pair_keys.count;

    w.contacts_next.count = 0;
    a := 0;
    b := 0;
    oc := w.contacts.count;
    kc := w.pair_keys.count;

    while a < oc || b < kc {
        if a < oc && (b >= kc || w.contacts[a].key < w.pair_keys[b]) {
            c := w.contacts[a];

            a += 1;

            // Contacts between bodies that are both at rest are kept as they are.
            ia := w.slot_dense[c.slot_a];
            ib := w.slot_dense[c.slot_b];

            if !is_mover(w, ia) && !is_mover(w, ib) {
                push(*w.contacts_next, c, w.alloc);
            } else if (c.flags & CONTACT_TOUCHING) != 0 {
                add_contact_event(w, .END_TOUCH, c, slot_id(w, c.slot_a), slot_id(w, c.slot_b));
            } else if (c.flags & CONTACT_OVERLAP) != 0 {
                sensor_event(w, .SENSOR_END, c);
            }
        } else if b < kc && (a >= oc || w.pair_keys[b] < w.contacts[a].key) {
            push(*w.contacts_next, make_contact(w, w.pair_keys[b]), w.alloc);
            b += 1;
        } else {
            push(*w.contacts_next, w.contacts[a], w.alloc);
            a += 1;
            b += 1;
        }
    }

    tmp := w.contacts;

    w.contacts = w.contacts_next;
    w.contacts_next = tmp;
}

make_contact :: (w: *World2D, key: u64) -> Contact2D {
    c: Contact2D;
    c.key = key;
    c.proxy_a = cast(s32) (key >> 32);
    c.proxy_b = cast(s32) (key & 0xffffffff);
    c.slot_a = w.proxies[c.proxy_a].slot;
    c.slot_b = w.proxies[c.proxy_b].slot;
    c.child_a = w.proxies[c.proxy_a].child;
    c.child_b = w.proxies[c.proxy_b].child;
    ia := w.slot_dense[c.slot_a];
    ib := w.slot_dense[c.slot_b];

    if w.shape[ia].sensor || w.shape[ib].sensor c.flags |= CONTACT_SENSOR;

    return c;
}

// Runs the narrowphase on every contact that has an awake moving body (in parallel chunks when
// the settings provide `parallel_for`), then reports begin and end events and wakes sleepers.
update_contacts :: (w: *World2D) {
    chunks := (w.contacts.count + PAIR_CHUNK - 1) / PAIR_CHUNK;
    pf := w.settings.parallel_for;

    if pf != null && chunks > 1 {
        pf(chunks, w, collide_chunk_work);
    } else {
        for 0..chunks - 1 collide_chunk(w, it);
    }

    for *c: w.contacts {
        if (c.flags & CONTACT_UPDATED) != 0 {
            w.stats.manifolds += 1;
            if (c.flags & CONTACT_TOUCHING) != 0 w.stats.touching_contacts += 1;
        }

        if (c.flags & CONTACT_CHANGED) != 0 {
            a := slot_id(w, c.slot_a);
            b := slot_id(w, c.slot_b);

            if (c.flags & CONTACT_SENSOR) != 0 {
                kind := ifx (c.flags & CONTACT_OVERLAP) != 0 then Event_Kind2D.SENSOR_BEGIN else .SENSOR_END;
                sensor_event(w, kind, c.*);
            } else if (c.flags & CONTACT_TOUCHING) != 0 {
                add_contact_event(w, .BEGIN_TOUCH, c.*, a, b);
            } else {
                add_contact_event(w, .END_TOUCH, c.*, a, b);
            }
        }

        // A body touched by an awake mover (or by a kinematic body that is moving) wakes up.
        if (c.flags & CONTACT_TOUCHING) != 0 {
            ia := w.slot_dense[c.slot_a];
            ib := w.slot_dense[c.slot_b];
            began := (c.flags & CONTACT_BEGAN) != 0;

            if is_mover(w, ia) && w.kind[ib] != .STATIC && !is_awake(w, ib) {
                if began || kinematic_moving(w, ia) wake_body(w, ib);
            }

            if is_mover(w, ib) && w.kind[ia] != .STATIC && !is_awake(w, ia) {
                if began || kinematic_moving(w, ib) wake_body(w, ia);
            }
        }

        c.flags &= ~(CONTACT_CHANGED | CONTACT_BEGAN | CONTACT_UPDATED);
    }
}

kinematic_moving :: (w: *World2D, i: s32) -> bool {
    return w.kind[i] == .KINEMATIC && (w.vel[i].x != 0 || w.vel[i].y != 0 || w.ang_vel[i] != 0);
}

collide_chunk_work :: (index: int, data: *void) {
    collide_chunk(cast(*World2D) data, index);
}

collide_chunk :: (w: *World2D, chunk: int) {
    first := chunk * PAIR_CHUNK;
    last := min(first + PAIR_CHUNK, w.contacts.count);
    for first..last - 1 collide_contact(w, *w.contacts[it]);
}

// Computes one contact's manifold from the bodies' current poses. Touching and overlap changes
// are flagged for the serial event pass; nothing outside the contact is written.
collide_contact :: (w: *World2D, c: *Contact2D) {
    ia := w.slot_dense[c.slot_a];
    ib := w.slot_dense[c.slot_b];

    if !is_mover(w, ia) && !is_mover(w, ib) return;

    sa := *w.shape[ia];
    sb := *w.shape[ib];
    poly_a := shape_child_poly(w, ia, c.child_a);
    poly_b := shape_child_poly(w, ib, c.child_b);
    xa := body_xf(w, ia);
    xb := body_xf(w, ib);

    m := collide_polys(*poly_a, xa, *poly_b, xb, w.settings.speculative_distance, w.settings.linear_slop);

    if m.count > 0 && sa.one_sided && !on_open_side(*poly_a, xa, xb.p) m.count = 0;
    if m.count > 0 && sb.one_sided && !on_open_side(*poly_b, xb, xa.p) m.count = 0;

    if m.count > 0 && sa.one_way && !lands_on_top(w, ia, ib, m.normal) m.count = 0;
    if m.count > 0 && sb.one_way && !lands_on_top(w, ib, ia, -m.normal) m.count = 0;

    old := c.manifold;

    for k: 0..m.count - 1 {
        for l: 0..old.count - 1 {
            if old.points[l].id == m.points[k].id {
                m.points[k].normal_impulse = old.points[l].normal_impulse;
                m.points[k].tangent_impulse = old.points[l].tangent_impulse;
                break;
            }
        }
    }

    c.manifold = m;
    c.friction = sqrt(sa.friction * sb.friction);
    c.restitution = max(sa.restitution, sb.restitution);
    c.flags |= CONTACT_UPDATED;

    if (c.flags & CONTACT_SENSOR) != 0 {
        overlap := false;
        for k: 0..m.count - 1 if m.points[k].separation < 0 overlap = true;

        was := (c.flags & CONTACT_OVERLAP) != 0;
        if overlap != was c.flags |= CONTACT_CHANGED;
        if overlap c.flags |= CONTACT_OVERLAP;
        else c.flags &= ~CONTACT_OVERLAP;
    } else {
        touching := m.count > 0;
        was := (c.flags & CONTACT_TOUCHING) != 0;

        if touching != was c.flags |= CONTACT_CHANGED;
        if touching && !was c.flags |= CONTACT_BEGAN;
        if touching c.flags |= CONTACT_TOUCHING;
        else c.flags &= ~CONTACT_TOUCHING;
    }
}

// Whether `point` is on the collidable (left) side of the chain segment `poly` at `xf`.
on_open_side :: (poly: *Poly2D, xf: Xf2D, point: Vec2) -> bool {
    left := rot_apply(xf.q, -poly.n[0]);
    a := xf_apply(xf, poly.v[0]);

    return dot(point - a, left) >= 0;
}

// Whether the other body `o` lands on the one-way platform body `p`: the contact normal (from
// the platform towards the other body) points up from its surface and the other body is not
// rising through it.
lands_on_top :: (w: *World2D, p: s32, o: s32, normal_from_platform: Vec2) -> bool {
    up := rot_apply(w.rot[p], .{ 0, 1 });
    if dot(normal_from_platform, up) <= 0.5 return false;

    relative := w.vel[o] - w.vel[p];

    return dot(relative, up) < 0.1;
}

add_contact_event :: (w: *World2D, kind: Event_Kind2D, c: Contact2D, a: Body2D_Id, b: Body2D_Id) {
    e: Event2D;
    e.kind = kind;
    e.a = a;
    e.b = b;
    e.normal = c.manifold.normal;
    if c.manifold.count > 0 e.point = c.manifold.points[0].point;

    push(*w.events, e, w.alloc);
}

sensor_event :: (w: *World2D, kind: Event_Kind2D, c: Contact2D) {
    e: Event2D;
    e.kind = kind;
    e.a = slot_id(w, c.slot_a);
    e.b = slot_id(w, c.slot_b);

    // The sensor is always reported first.
    ia := w.slot_dense[c.slot_a];
    if !w.shape[ia].sensor {
        t := e.a;
        e.a = e.b;
        e.b = t;
    }

    push(*w.events, e, w.alloc);
}

// Whether body `i` is a dynamic body the solver is moving this step.
is_solved :: inline (w: *World2D, i: s32) -> bool {
    return w.kind[i] == .DYNAMIC && (w.flags[i] & BODY_AWAKE) != 0;
}

uf_find :: (parent: *s32, i: s32) -> s32 {
    x := i;
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }

    return x;
}

uf_union :: (parent: *s32, a: s32, b: s32) {
    ra := uf_find(parent, a);
    rb := uf_find(parent, b);

    if ra == rb return;

    // The smaller index becomes the root, so islands are numbered by their first body.
    if ra < rb parent[rb] = ra;
    else parent[ra] = rb;
}

// The dynamic awake body that decides which island a constraint belongs to, or -1.
anchor_body :: (w: *World2D, ia: s32, ib: s32) -> s32 {
    if ia >= 0 && is_solved(w, ia) return ia;
    if ib >= 0 && is_solved(w, ib) return ib;

    return -1;
}

// Groups awake dynamic bodies into islands (union-find over touching contacts and joints), and
// lays out each island's bodies, contacts, joints and solver states in contiguous ranges, in
// ascending body and contact order.
build_islands :: (w: *World2D) {
    n := w.pos.count;

    set_count(*w.uf_parent, n, w.alloc);
    set_count(*w.island_of, n, w.alloc);
    set_count(*w.body_local, n, w.alloc);
    parent := w.uf_parent.data;

    for 0..n - 1 {
        parent[it] = cast(s32) it;
        w.island_of[it] = -1;
    }

    for *c: w.contacts {
        if (c.flags & CONTACT_TOUCHING) == 0 continue;

        ia := w.slot_dense[c.slot_a];
        ib := w.slot_dense[c.slot_b];
        if is_solved(w, ia) && is_solved(w, ib) uf_union(parent, ia, ib);
    }

    for *j: w.joints {
        if !j.alive continue;

        ia := joint_dense(w, j.slot_a);
        ib := joint_dense(w, j.slot_b);
        if ia >= 0 && ib >= 0 && is_solved(w, ia) && is_solved(w, ib) uf_union(parent, ia, ib);
    }

    count: s32 = 0;

    for i: 0..n - 1 {
        if !is_solved(w, cast(s32) i) continue;

        root := uf_find(parent, cast(s32) i);
        if root == i {
            w.island_of[i] = count;
            count += 1;
        } else {
            w.island_of[i] = w.island_of[root];
        }
    }

    set_count(*w.islands, count, w.alloc);
    for *isl: w.islands isl.* = .{};

    // Pass one: how many bodies, contacts, joints and ghost states each island has.
    for i: 0..n - 1 {
        if w.island_of[i] >= 0 w.islands[w.island_of[i]].body_count += 1;
    }

    total_contacts: s32 = 0;

    for *c: w.contacts {
        if (c.flags & CONTACT_TOUCHING) == 0 continue;

        ia := w.slot_dense[c.slot_a];
        ib := w.slot_dense[c.slot_b];
        d := anchor_body(w, ia, ib);

        if d < 0 continue;

        isl := *w.islands[w.island_of[d]];
        isl.contact_count += 1;
        if !is_solved(w, ia) isl.state_count += 1;
        if !is_solved(w, ib) isl.state_count += 1;

        total_contacts += 1;
    }

    total_joints: s32 = 0;

    for *j: w.joints {
        if !j.alive continue;

        ia := joint_dense(w, j.slot_a);
        ib := joint_dense(w, j.slot_b);
        d := anchor_body(w, ia, ib);

        if d < 0 continue;

        isl := *w.islands[w.island_of[d]];
        isl.joint_count += 1;
        if ia >= 0 && !is_solved(w, ia) isl.state_count += 1;
        if ib >= 0 && !is_solved(w, ib) isl.state_count += 1;

        total_joints += 1;
    }

    // Pass two: offsets.
    body_at: s32 = 0;
    contact_at: s32 = 0;
    joint_at: s32 = 0;
    state_at: s32 = 0;

    for *isl: w.islands {
        isl.body_begin = body_at;
        isl.contact_begin = contact_at;
        isl.joint_begin = joint_at;
        isl.state_begin = state_at;
        body_at += isl.body_count;
        contact_at += isl.contact_count;
        joint_at += isl.joint_count;
        isl.state_count += isl.body_count;
        state_at += isl.state_count;
        isl.body_count = 0;
        isl.contact_count = 0;
        isl.joint_count = 0;
    }

    set_count(*w.island_bodies, body_at, w.alloc);
    set_count(*w.island_contacts, contact_at, w.alloc);
    set_count(*w.island_joints, joint_at, w.alloc);
    set_count(*w.states, state_at, w.alloc);
    set_count(*w.contact_constraints, contact_at, w.alloc);

    // Pass three: fill the lists.
    for i: 0..n - 1 {
        k := w.island_of[i];
        if k < 0 continue;

        isl := *w.islands[k];
        w.island_bodies[isl.body_begin + isl.body_count] = cast(s32) i;
        w.body_local[i] = isl.state_begin + isl.body_count;
        isl.body_count += 1;
    }

    for *c, ci: w.contacts {
        if (c.flags & CONTACT_TOUCHING) == 0 continue;

        d := anchor_body(w, w.slot_dense[c.slot_a], w.slot_dense[c.slot_b]);
        if d < 0 continue;

        isl := *w.islands[w.island_of[d]];
        w.island_contacts[isl.contact_begin + isl.contact_count] = cast(s32) ci;
        isl.contact_count += 1;
    }

    for *j, ji: w.joints {
        if !j.alive continue;

        d := anchor_body(w, joint_dense(w, j.slot_a), joint_dense(w, j.slot_b));
        if d < 0 continue;

        isl := *w.islands[w.island_of[d]];
        w.island_joints[isl.joint_begin + isl.joint_count] = cast(s32) ji;
        isl.joint_count += 1;
    }

    w.stats.islands = count;
    w.stats.awake_bodies = body_at;
    w.stats.solver_iterations = cast(s64) (contact_at + joint_at) * w.settings.sub_steps
        * (w.settings.solver_iterations + w.settings.relax_iterations);
}

// The dense index of the body in a slot, or -1 for none.
joint_dense :: (w: *World2D, slot: s32) -> s32 {
    if slot < 0 return -1;

    return w.slot_dense[slot];
}

// Moves kinematic bodies by the same arithmetic the solver applies to their copies in islands.
integrate_kinematic_bodies :: (w: *World2D, dt: float) {
    sub_steps := w.settings.sub_steps;
    h := dt / cast(float) sub_steps;

    for i: 0..w.pos.count - 1 {
        if w.kind[i] != .KINEMATIC continue;

        v := w.vel[i];
        wz := w.ang_vel[i];
        dp: Vec2;
        dq: Rot2;

        for 0..sub_steps - 1 {
            dp = dp + v * h;
            if wz != 0 dq = rot_integrate(dq, h * wz);
        }

        w.pos[i] = w.pos[i] + dp;
        w.rot[i] = rot_normalize(rot_mul(dq, w.rot[i]));
    }
}

// Brings the broadphase boxes of every moving body up to date.
refresh_movers :: (w: *World2D) {
    for i: 0..w.pos.count - 1 {
        if is_mover(w, cast(s32) i) refresh_proxies(w, cast(s32) i, false);
    }
}

// Updates resting timers and puts islands that have been still long enough to sleep.
update_sleep :: (w: *World2D, dt: float) {
    if !w.settings.enable_sleep {
        for 0..w.pos.count - 1 w.sleep_time[it] = 0;
        return;
    }

    threshold := w.settings.sleep_threshold;

    for i: 0..w.pos.count - 1 {
        if !is_solved(w, cast(s32) i) continue;

        speed := max(length(w.vel[i]), abs(w.ang_vel[i]) * w.shape[i].extent);
        if speed > threshold || (w.flags[i] & BODY_ALLOW_SLEEP) == 0 {
            w.sleep_time[i] = 0;
        } else {
            w.sleep_time[i] += dt;
        }
    }

    // Dynamic bodies touching a moving kinematic body cannot rest.
    for *c: w.contacts {
        if (c.flags & CONTACT_TOUCHING) == 0 continue;

        ia := w.slot_dense[c.slot_a];
        ib := w.slot_dense[c.slot_b];

        if kinematic_moving(w, ia) && is_solved(w, ib) w.sleep_time[ib] = 0;
        if kinematic_moving(w, ib) && is_solved(w, ia) w.sleep_time[ia] = 0;
    }

    for *isl: w.islands {
        rest := FLOAT_MAX;

        for k: 0..isl.body_count - 1 {
            i := w.island_bodies[isl.body_begin + k];
            rest = min(rest, w.sleep_time[i]);
        }

        if rest < w.settings.time_to_sleep continue;

        id := w.next_sleep_id;

        w.next_sleep_id += 1;

        for k: 0..isl.body_count - 1 {
            i := w.island_bodies[isl.body_begin + k];
            w.flags[i] &= ~BODY_AWAKE;
            w.vel[i] = .{};
            w.ang_vel[i] = 0;
            w.sleep_island[i] = id;
        }
    }
}
