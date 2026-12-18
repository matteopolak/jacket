// The constraint solver: sequential impulses with warm starting. Contacts and joint rows are solved
// one island at a time; an island reads and writes only its own bodies, so islands can run in any
// order, or at once, with the same result.
#scope_module

// A contact point prepared for solving. Anchors are fixed for the step; the separation is
// re-evaluated every substep from the bodies' current poses.
Contact_Constraint :: struct {
    ia: s32;
    ib: s32;
    manifold: s32;
    point: s32;
    normal: Vec3;
    t1: Vec3;
    t2: Vec3;
    ra: Vec3; // from each body's center to the contact, at the start of the step
    rb: Vec3;
    local_a: Vec3; // the same points in each body's own frame
    local_b: Vec3;
    base_separation: float;
    normal_mass: float;
    t1_mass: float;
    t2_mass: float;
    bias_rate: float; // the contact's softness, see `make_soft`
    mass_scale: float;
    impulse_scale: float;
    restitution: float;
    approach: float; // normal speed before solving
    friction: float;
    normal_impulse: float;
    t1_impulse: float;
    t2_impulse: float;
    max_impulse: float; // the largest normal impulse any substep applied
}

// One scalar constraint: `d . (vb - va) + jwa . wa + jwb . wb` driven to `-bias`, with the
// accumulated impulse kept within [`lo`, `hi`].
Row :: struct {
    ia: s32;
    ib: s32;
    d: Vec3;
    jwa: Vec3;
    jwb: Vec3;
    mass: float;
    bias: float;
    lo: float;
    hi: float;
    impulse: float;
    active: bool;
}

// The spring-damper constants of a soft constraint with the given stiffness and damping over a
// step of `h` seconds (Catto's soft step): the speed it pulls back at per unit overlap, and how much of
// the rigid impulse and of the accumulated impulse to use.
make_soft :: (hertz: float, zeta: float, h: float) -> bias_rate: float, mass_scale: float, impulse_scale: float {
    if hertz <= 0 return 0, 1, 0;

    omega := 2 * PI * hertz;
    a1 := 2 * zeta + h * omega;
    a2 := h * omega * a1;
    a3 := 1 / (1 + a2);

    return omega / a1, a2 * a3, a3;
}

// Computes the contact constraints of an island's range, for substeps of `h` seconds.
prepare_contacts :: (world: *Physics_World, first: s32, last: s32, h: float) {
    s := *world.bodies;
    st := *world.settings;

    hertz := min(st.contact_hertz, 0.25 / h);
    soft_rate, soft_mass, soft_impulse := make_soft(hertz, st.contact_damping_ratio, h);
    stiff_rate, stiff_mass, stiff_impulse := make_soft(2 * hertz, st.contact_damping_ratio, h);

    for ci: first..last - 1 {
        c := *world.contact_cons[ci];
        m := *world.manifolds[c.manifold];
        p := *m.points[c.point];
        n := m.normal;
        t1, t2 := tangents(n);

        c.normal = n;
        c.t1 = t1;
        c.t2 = t2;
        c.ra = p.position - s.com[c.ia];
        c.rb = p.position - s.com[c.ib];
        c.local_a = conjugate(s.rot[c.ia]) * c.ra;
        c.local_b = conjugate(s.rot[c.ib]) * c.rb;
        c.base_separation = p.separation;

        ima := s.inv_mass[c.ia];
        imb := s.inv_mass[c.ib];
        iia := *s.inv_inertia[c.ia];
        iib := *s.inv_inertia[c.ib];

        c.normal_mass = effective_mass(ima, imb, iia.*, iib.*, c.ra, c.rb, n);
        c.t1_mass = effective_mass(ima, imb, iia.*, iib.*, c.ra, c.rb, t1);
        c.t2_mass = effective_mass(ima, imb, iia.*, iib.*, c.ra, c.rb, t2);

        dv := s.lin_vel[c.ib] + cross(s.ang_vel[c.ib], c.rb) - s.lin_vel[c.ia] - cross(s.ang_vel[c.ia], c.ra);

        c.approach = dot(dv, n);

        c.friction = sqrt(s.friction[c.ia] * s.friction[c.ib]);
        c.restitution = max(s.restitution[c.ia], s.restitution[c.ib]);

        // Contacts with something immovable are stiffer.
        if ima == 0 || imb == 0 {
            c.bias_rate = stiff_rate;
            c.mass_scale = stiff_mass;
            c.impulse_scale = stiff_impulse;
        } else {
            c.bias_rate = soft_rate;
            c.mass_scale = soft_mass;
            c.impulse_scale = soft_impulse;
        }

        c.max_impulse = 0;

        if st.warm_start {
            f := st.warm_start_factor;
            c.normal_impulse = p.normal_impulse * f;
            c.t1_impulse = p.tangent_impulse[0] * f;
            c.t2_impulse = p.tangent_impulse[1] * f;
        } else {
            c.normal_impulse = 0;
            c.t1_impulse = 0;
            c.t2_impulse = 0;
        }
    }
}

// The inverse of the mass felt along `dir` at anchors `ra` and `rb`.
effective_mass :: inline (ima: float, imb: float, iia: Mat3, iib: Mat3, ra: Vec3, rb: Vec3, dir: Vec3) -> float {
    rna := cross(ra, dir);
    rnb := cross(rb, dir);
    k := ima + imb + dot(rna, iia * rna) + dot(rnb, iib * rnb);
    return ifx k > 0.000000001 then 1 / k else 0;
}

// Applies impulse `p` to body b and `-p` to body a at the contact.
apply_contact_impulse :: inline (s: *Body_Store, c: *Contact_Constraint, p: Vec3) {
    if s.kind[c.ia] == .DYNAMIC {
        s.lin_vel[c.ia] -= p * s.inv_mass[c.ia];
        s.ang_vel[c.ia] -= s.inv_inertia[c.ia] * cross(c.ra, p);
    }

    if s.kind[c.ib] == .DYNAMIC {
        s.lin_vel[c.ib] += p * s.inv_mass[c.ib];
        s.ang_vel[c.ib] += s.inv_inertia[c.ib] * cross(c.rb, p);
    }
}

// Re-applies last substep's impulses at the start of a substep.
warm_start_contacts :: (world: *Physics_World, first: s32, last: s32) {
    s := *world.bodies;

    for ci: first..last - 1 {
        c := *world.contact_cons[ci];
        apply_contact_impulse(s, c, c.normal * c.normal_impulse + c.t1 * c.t1_impulse + c.t2 * c.t2_impulse);
    }
}

// One Gauss-Seidel pass over contacts: friction first, so the normal wins. With `use_bias` the
// overlap is pushed out softly; without it (the relax pass) the pushing speed is taken back out.
solve_contacts :: (world: *Physics_World, first: s32, last: s32, h: float, use_bias: bool, reverse: bool) {
    s := *world.bodies;
    st := *world.settings;
    inv_h := 1 / h;

    for k: first..last - 1 {
        ci := ifx reverse then last - 1 - (k - first) else k;
        c := *world.contact_cons[ci];

        // Where the contact is now, given how the bodies have moved this step.
        pa := s.com[c.ia] + s.rot[c.ia] * c.local_a;
        pb := s.com[c.ib] + s.rot[c.ib] * c.local_b;
        sep := dot(pb - pa, c.normal) + c.base_separation + st.linear_slop;

        bias := 0.0;
        mass_scale := 1.0;
        impulse_scale := 0.0;

        if sep > 0 {
            bias = sep * inv_h;
        } else if use_bias {
            bias = max(c.bias_rate * sep, -st.contact_push_speed);
            mass_scale = c.mass_scale;
            impulse_scale = c.impulse_scale;
        }

        dv := s.lin_vel[c.ib] + cross(s.ang_vel[c.ib], c.rb) - s.lin_vel[c.ia] - cross(s.ang_vel[c.ia], c.ra);
        vn := dot(dv, c.normal);
        ln := -c.normal_mass * mass_scale * (vn + bias) - impulse_scale * c.normal_impulse;
        newn := max(c.normal_impulse + ln, 0);

        ln = newn - c.normal_impulse;
        c.normal_impulse = newn;
        c.max_impulse = max(c.max_impulse, newn);
        apply_contact_impulse(s, c, c.normal * ln);

        // Friction after the normal, with the limit from the impulse just found.
        dv = s.lin_vel[c.ib] + cross(s.ang_vel[c.ib], c.rb) - s.lin_vel[c.ia] - cross(s.ang_vel[c.ia], c.ra);
        max_f := c.friction * c.normal_impulse;

        l1 := -c.t1_mass * dot(dv, c.t1);
        new1 := clamp(c.t1_impulse + l1, -max_f, max_f);

        l1 = new1 - c.t1_impulse;
        c.t1_impulse = new1;

        l2 := -c.t2_mass * dot(dv, c.t2);
        new2 := clamp(c.t2_impulse + l2, -max_f, max_f);

        l2 = new2 - c.t2_impulse;
        c.t2_impulse = new2;

        apply_contact_impulse(s, c, c.t1 * l1 + c.t2 * l2);
    }
}

// Bounces contacts that were pressed together hard enough, once the substeps are done.
apply_restitution :: (world: *Physics_World, first: s32, last: s32) {
    s := *world.bodies;
    threshold := world.settings.restitution_threshold;

    for ci: first..last - 1 {
        c := *world.contact_cons[ci];
        if c.restitution <= 0 || c.approach > -threshold || c.max_impulse <= 0 continue;

        dv := s.lin_vel[c.ib] + cross(s.ang_vel[c.ib], c.rb) - s.lin_vel[c.ia] - cross(s.ang_vel[c.ia], c.ra);
        vn := dot(dv, c.normal);
        ln := -c.normal_mass * (vn + c.restitution * c.approach);
        newn := max(c.normal_impulse + ln, 0);

        ln = newn - c.normal_impulse;
        c.normal_impulse = newn;
        apply_contact_impulse(s, c, c.normal * ln);
    }
}

// Stores the solved impulses back into the manifolds for the next step's warm start.
store_contact_impulses :: (world: *Physics_World, first: s32, last: s32) {
    for ci: first..last - 1 {
        c := *world.contact_cons[ci];
        p := *world.manifolds[c.manifold].points[c.point];
        p.normal_impulse = c.normal_impulse;
        p.tangent_impulse[0] = c.t1_impulse;
        p.tangent_impulse[1] = c.t2_impulse;
    }
}

// Sets up row `k` of a joint's rows: a linear constraint along `d` at anchors `ra`, `rb`.
set_linear_row :: (world: *Physics_World, rows: *Row, k: int, ia: s32, ib: s32, d: Vec3, ra: Vec3, rb: Vec3, bias: float, lo: float, hi: float) {
    s := *world.bodies;
    r := *rows[k];
    r.ia = ia;
    r.ib = ib;
    r.d = d;
    r.jwa = -cross(ra, d);
    r.jwb = cross(rb, d);
    finish_row(s, r, bias, lo, hi);
}

// Sets up row `k`: an angular constraint about `axis`.
set_angular_row :: (world: *Physics_World, rows: *Row, k: int, ia: s32, ib: s32, axis: Vec3, bias: float, lo: float, hi: float) {
    s := *world.bodies;
    r := *rows[k];
    r.ia = ia;
    r.ib = ib;
    r.d = .{};
    r.jwa = -axis;
    r.jwb = axis;
    finish_row(s, r, bias, lo, hi);
}

// Computes a row's effective mass and activates it.
finish_row :: (s: *Body_Store, r: *Row, bias: float, lo: float, hi: float) {
    k := (s.inv_mass[r.ia] + s.inv_mass[r.ib]) * dot(r.d, r.d)
       + dot(r.jwa, s.inv_inertia[r.ia] * r.jwa) + dot(r.jwb, s.inv_inertia[r.ib] * r.jwb);

    r.mass = ifx k > 0.000000001 then 1 / k else 0;
    r.bias = bias;
    r.lo = lo;
    r.hi = hi;
    r.active = r.mass > 0;
}

// Builds the rows of joint `ji` from the current poses of its bodies and warm starts them.
prepare_joint :: (world: *Physics_World, ji: s32, dt: float) {
    s := *world.bodies;
    st := *world.settings;
    j := *world.joints[ji];
    rows := world.rows.data + ji * JOINT_MAX_ROWS;

    for k: 0..JOINT_MAX_ROWS - 1 rows[k].active = false;

    ia := dense_index(world, j.a);
    ib := dense_index(world, j.b);
    inv_dt := 1 / dt;
    beta := st.joint_baumgarte * inv_dt;

    qa := s.rot[ia];
    qb := s.rot[ib];
    ra := qa * (j.local_a - s.com_local[ia]);
    rb := qb * (j.local_b - s.com_local[ib]);
    pa := s.com[ia] + ra;
    pb := s.com[ib] + rb;
    err := pb - pa;

    axis_a := qa * j.axis_a;
    axis_b := qb * j.axis_b;
    big := FLT_BIG;
    max_corr := st.max_correction * inv_dt;

    if j.type == .DISTANCE {
        len := vlen(err);
        dir := ifx len > EPSILON then err * (1 / len) else Vec3.{ 0, 1, 0 };

        if j.limit_enabled && j.upper > j.lower + 0.00001 {
            c_min := len - j.lower;
            if c_min < 0.05 set_linear_row(world, rows, 0, ia, ib, dir, ra, rb, ifx c_min < 0 then clamp(beta * c_min, -max_corr, 0) else c_min * inv_dt, 0, big);
            c_max := j.upper - len;
            if c_max < 0.05 set_linear_row(world, rows, 1, ia, ib, -dir, ra, rb, ifx c_max < 0 then clamp(beta * c_max, -max_corr, 0) else c_max * inv_dt, 0, big);
        } else {
            target := ifx j.limit_enabled then j.lower else len;
            set_linear_row(world, rows, 0, ia, ib, dir, ra, rb, clamp(beta * (len - target), -max_corr, max_corr), -big, big);
        }
    } else {
        // Point constraint on the three world axes.
        axes := Vec3.[.{ 1, 0, 0 }, .{ 0, 1, 0 }, .{ 0, 0, 1 }];

        if j.type == .SLIDER {
            t1, t2 := tangents(axis_a);
            set_linear_row(world, rows, 0, ia, ib, t1, ra, rb, clamp(beta * dot(err, t1), -max_corr, max_corr), -big, big);
            set_linear_row(world, rows, 1, ia, ib, t2, ra, rb, clamp(beta * dot(err, t2), -max_corr, max_corr), -big, big);
        } else {
            for k: 0..2 set_linear_row(world, rows, k, ia, ib, axes[k], ra, rb, clamp(beta * dot(err, axes[k]), -max_corr, max_corr), -big, big);
        }
    }

    if j.type == .FIXED || j.type == .SLIDER {
        // Lock the relative rotation: the error is the vector part of qb * conj(qa * ref).
        target := qa * j.ref_rot;
        e := qb * conjugate(target);
        sign := ifx e.w < 0 then -2.0 else 2.0;
        ev := Vec3.{ e.x, e.y, e.z } * sign;

        for k: 0..2 set_angular_row(world, rows, 3 + k, ia, ib, Vec3.[.{ 1, 0, 0 }, .{ 0, 1, 0 }, .{ 0, 0, 1 }][k], clamp(beta * ev.e[k], -max_corr, max_corr), -big, big);
    }

    if j.type == .HINGE {
        e := cross(axis_a, axis_b);
        u, v := tangents(axis_a);

        set_angular_row(world, rows, 3, ia, ib, u, clamp(beta * dot(e, u), -max_corr, max_corr), -big, big);
        set_angular_row(world, rows, 4, ia, ib, v, clamp(beta * dot(e, v), -max_corr, max_corr), -big, big);

        pa_w := qa * j.perp_a;
        pb_w := qb * j.perp_b;
        theta := datan2(dot(cross(pa_w, pb_w), axis_a), dot(pa_w, pb_w));

        if j.limit_enabled {
            c_lo := theta - j.lower;
            if c_lo < 0.05 set_angular_row(world, rows, 5, ia, ib, axis_a, ifx c_lo < 0 then clamp(beta * c_lo, -max_corr, 0) else c_lo * inv_dt, 0, big);
            c_hi := j.upper - theta;
            if c_hi < 0.05 set_angular_row(world, rows, 6, ia, ib, -axis_a, ifx c_hi < 0 then clamp(beta * c_hi, -max_corr, 0) else c_hi * inv_dt, 0, big);
        }

        if j.motor_enabled {
            limit := j.max_motor_force * dt;
            set_angular_row(world, rows, 7, ia, ib, axis_a, -j.motor_speed, -limit, limit);
        }
    }

    if j.type == .SLIDER {
        x := dot(axis_a, err);

        if j.limit_enabled {
            c_lo := x - j.lower;
            if c_lo < 0.05 set_linear_row(world, rows, 5, ia, ib, axis_a, ra, rb, ifx c_lo < 0 then clamp(beta * c_lo, -max_corr, 0) else c_lo * inv_dt, 0, big);
            c_hi := j.upper - x;
            if c_hi < 0.05 set_linear_row(world, rows, 6, ia, ib, -axis_a, ra, rb, ifx c_hi < 0 then clamp(beta * c_hi, -max_corr, 0) else c_hi * inv_dt, 0, big);
        }

        if j.motor_enabled {
            limit := j.max_motor_force * dt;
            set_linear_row(world, rows, 7, ia, ib, axis_a, ra, rb, -j.motor_speed, -limit, limit);
        }
    }

    if j.type == .BALL && j.cone_enabled {
        c := dot(axis_a, axis_b);
        swing := dacos(c);
        free := j.cone_angle - swing;

        if free < 0.05 {
            sw_axis := cross(axis_a, axis_b);
            if vlen2(sw_axis) > EPSILON {
                // Rotating b about `sw_axis` increases the swing; push it back.
                set_angular_row(world, rows, 3, ia, ib, -vnorm(sw_axis), ifx free < 0 then clamp(beta * free, -max_corr, 0) else free * inv_dt, 0, big);
            }
        }
    }

    // Warm start.
    for k: 0..JOINT_MAX_ROWS - 1 {
        r := *rows[k];
        if !r.active {
            j.lambda[k] = 0;
            continue;
        }

        r.impulse = clamp(j.lambda[k] * st.warm_start_factor, r.lo, r.hi);
        if !st.warm_start r.impulse = 0;

        apply_row(s, r, r.impulse);
    }
}

// Applies impulse `l` along a row.
apply_row :: inline (s: *Body_Store, r: *Row, l: float) {
    if s.kind[r.ia] == .DYNAMIC {
        s.lin_vel[r.ia] -= r.d * (s.inv_mass[r.ia] * l);
        s.ang_vel[r.ia] += s.inv_inertia[r.ia] * r.jwa * l;
    }

    if s.kind[r.ib] == .DYNAMIC {
        s.lin_vel[r.ib] += r.d * (s.inv_mass[r.ib] * l);
        s.ang_vel[r.ib] += s.inv_inertia[r.ib] * r.jwb * l;
    }
}

// One Gauss-Seidel pass over the rows of joint `ji`.
solve_joint :: (world: *Physics_World, ji: s32) {
    s := *world.bodies;
    rows := world.rows.data + ji * JOINT_MAX_ROWS;

    for k: 0..JOINT_MAX_ROWS - 1 {
        r := *rows[k];
        if !r.active continue;

        cdot := dot(r.d, s.lin_vel[r.ib] - s.lin_vel[r.ia]) + dot(r.jwa, s.ang_vel[r.ia]) + dot(r.jwb, s.ang_vel[r.ib]);
        l := -r.mass * (cdot + r.bias);
        new_impulse := clamp(r.impulse + l, r.lo, r.hi);

        l = new_impulse - r.impulse;
        r.impulse = new_impulse;
        apply_row(s, r, l);
    }
}

// Saves a joint's accumulated impulses.
store_joint :: (world: *Physics_World, ji: s32) {
    j := *world.joints[ji];
    rows := world.rows.data + ji * JOINT_MAX_ROWS;
    for k: 0..JOINT_MAX_ROWS - 1 j.lambda[k] = ifx rows[k].active then rows[k].impulse else 0;
}

// Solves one island over the whole fixed step, in substeps: each integrates velocities, warm
// starts, solves with a soft push out of overlaps, moves the bodies, and relaxes the push away.
// Touches only the island's own bodies and constraints.
solve_island :: (index: int, data: *void) {
    world := cast(*Physics_World) data;
    st := *world.settings;
    s := *world.bodies;
    c0 := world.island_contact_start[index];
    c1 := world.island_contact_start[index + 1];
    j0 := world.island_joint_start[index];
    j1 := world.island_joint_start[index + 1];
    b0 := world.island_body_start[index];
    b1 := world.island_body_start[index + 1];

    substeps := max(st.solver_substeps, 1);
    h := st.fixed_dt / cast(float) substeps;

    prepare_contacts(world, c0, c1, h);

    for sub: 0..substeps - 1 {
        integrate_island_velocities(world, b0, b1, h);

        for k: j0..j1 - 1 prepare_joint(world, world.joint_order[k], h);

        warm_start_contacts(world, c0, c1);

        // Sweeping forwards and backwards in turn keeps the solution from leaning one way.
        for it: 0..st.velocity_iterations - 1 {
            for k: j0..j1 - 1 solve_joint(world, world.joint_order[k]);
            solve_contacts(world, c0, c1, h, true, it & 1 == 1);
        }

        integrate_island_positions(world, b0, b1, h);

        for it: 0..st.relax_iterations - 1 solve_contacts(world, c0, c1, h, false, it & 1 == 1);
        for k: j0..j1 - 1 store_joint(world, world.joint_order[k]);
    }

    apply_restitution(world, c0, c1);
    store_contact_impulses(world, c0, c1);

    for k: b0..b1 - 1 {
        i := world.island_bodies[k];
        s.force[i] = .{};
        s.torque[i] = .{};
    }
}

// Applies gravity, forces and damping to the island's bodies for a substep of `h`, and clamps speeds.
integrate_island_velocities :: (world: *Physics_World, first: s32, last: s32, h: float) {
    s := *world.bodies;
    st := *world.settings;

    for k: first..last - 1 {
        i := world.island_bodies[k];

        v := s.lin_vel[i] + (st.gravity * s.gravity_scale[i] + s.force[i] * s.inv_mass[i]) * h;
        w := s.ang_vel[i] + s.inv_inertia[i] * s.torque[i] * h;

        v = v * (1 / (1 + h * s.lin_damp[i]));
        w = w * (1 / (1 + h * s.ang_damp[i]));

        speed := vlen(v);
        if speed > st.max_linear_speed v = v * (st.max_linear_speed / speed);

        spin := vlen(w);
        if spin > st.max_angular_speed w = w * (st.max_angular_speed / spin);

        s.lin_vel[i] = v;
        s.ang_vel[i] = w;
    }
}

// Moves the island's bodies by their velocities for a substep of `h`.
integrate_island_positions :: (world: *Physics_World, first: s32, last: s32, h: float) {
    s := *world.bodies;

    for k: first..last - 1 {
        i := world.island_bodies[k];
        s.com[i] += s.lin_vel[i] * h;
        s.rot[i] = quat_integrate(s.rot[i], s.ang_vel[i], h);

        if s.inv_mass[i] > 0 s.inv_inertia[i] = mat3_rotated(from_quat(Mat3, s.rot[i]), s.inv_inertia_local[i]);
    }
}
