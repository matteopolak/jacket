// The constraint solver: soft-constraint sequential impulses with sub-stepping. Each island is
// solved on its own private copy of the bodies it touches (see `Body_State`), so islands can run
// on different threads and give the same bits as running them one after another.
//
// Per sub-step: integrate velocities, warm start, solve with a bias that pushes bodies out of
// penetration, integrate positions, then relax (solve again without the bias, which removes the
// energy the bias added). After the last sub-step restitution is applied and the accumulated
// impulses are stored on the contacts for the next step.

#scope_module

// The soft-constraint coefficients for a spring of the given frequency and damping, over a
// sub-step of length `h`.
Softness :: struct {
    bias_rate: float;
    mass_scale: float;
    impulse_scale: float;
}

make_soft :: (hertz: float, zeta: float, h: float) -> Softness {
    if hertz == 0 return .{ 0, 1, 0 };

    omega := 2 * cast(float) PI * hertz;
    a1 := 2 * zeta + h * omega;
    a2 := h * omega * a1;
    a3 := 1 / (1 + a2);

    return .{ omega / a1, a2 * a3, a3 };
}

Constraint_Point :: struct {
    anchor_a: Vec2;
    anchor_b: Vec2;
    adjusted_separation: float;
    normal_mass: float;
    tangent_mass: float;
    relative_velocity: float;
    normal_impulse: float;
    tangent_impulse: float;
    max_normal_impulse: float;
}

// A touching contact prepared for solving, referring to bodies by their solver state indices.
Contact_Constraint :: struct {
    sa: s32;
    sb: s32;
    normal: Vec2;
    friction: float;
    restitution: float;
    softness: Softness;
    points: [2] Constraint_Point;
    count: s32;
}

// Fills `s` from kinematic or static body `i` (a ghost: this island's private copy).
fill_ghost :: (w: *World2D, s: *Body_State, i: s32) {
    s.* = .{};

    if w.kind[i] == .KINEMATIC {
        s.v = w.vel[i];
        s.w = w.ang_vel[i];
    }
}

// Solves one island for one step and writes the results back to its bodies and contacts.
solve_island :: (w: *World2D, index: int) {
    isl := w.islands[index];
    dt := w.step_dt;
    sub_steps := w.settings.sub_steps;
    h := dt / cast(float) sub_steps;
    inv_h := 1 / h;
    states := w.states.data;

    for k: 0..isl.body_count - 1 {
        i := w.island_bodies[isl.body_begin + k];
        s := *states[isl.state_begin + k];
        s.* = .{};
        s.v = w.vel[i];
        s.w = w.ang_vel[i];
        s.inv_m = w.inv_mass[i];
        s.inv_i = w.inv_inertia[i];
    }

    ghost := isl.state_begin + isl.body_count;

    contact_hertz := min(w.settings.contact_hertz, 0.25 * inv_h);
    contact_soft := make_soft(contact_hertz, w.settings.contact_damping_ratio, h);
    static_soft := make_soft(2 * contact_hertz, w.settings.contact_damping_ratio, h);
    joint_soft := make_soft(min(w.settings.joint_hertz, 0.25 * inv_h), w.settings.joint_damping_ratio, h);

    for k: 0..isl.contact_count - 1 {
        c := *w.contacts[w.island_contacts[isl.contact_begin + k]];
        cc := *w.contact_constraints[isl.contact_begin + k];
        ia := w.slot_dense[c.slot_a];
        ib := w.slot_dense[c.slot_b];

        if is_solved(w, ia) {
            cc.sa = w.body_local[ia];
        } else {
            cc.sa = ghost;
            fill_ghost(w, *states[ghost], ia);
            ghost += 1;
        }

        if is_solved(w, ib) {
            cc.sb = w.body_local[ib];
        } else {
            cc.sb = ghost;
            fill_ghost(w, *states[ghost], ib);
            ghost += 1;
        }

        prepare_contact(w, c, cc, *states[cc.sa], *states[cc.sb], contact_soft, static_soft);
    }

    for k: 0..isl.joint_count - 1 {
        j := *w.joints[w.island_joints[isl.joint_begin + k]];
        ia := joint_dense(w, j.slot_a);
        ib := joint_dense(w, j.slot_b);

        j.sa = -1;
        j.sb = -1;

        if ia >= 0 {
            if is_solved(w, ia) {
                j.sa = w.body_local[ia];
            } else {
                j.sa = ghost;
                fill_ghost(w, *states[ghost], ia);
                ghost += 1;
            }
        }

        if ib >= 0 {
            if is_solved(w, ib) {
                j.sb = w.body_local[ib];
            } else {
                j.sb = ghost;
                fill_ghost(w, *states[ghost], ib);
                ghost += 1;
            }
        }

        prepare_joint(w, j, ia, ib, states, joint_soft, h);
    }

    iterations := w.settings.solver_iterations;
    relaxations := w.settings.relax_iterations;
    max_speed := w.settings.max_linear_speed;
    max_spin := 0.25 * cast(float) PI * inv_h;
    push_velocity := w.settings.contact_push_velocity;
    slop := w.settings.linear_slop;
    gravity := w.settings.gravity;

    for 0..sub_steps - 1 {
        // Integrate velocities.
        for k: 0..isl.body_count - 1 {
            i := w.island_bodies[isl.body_begin + k];
            s := *states[isl.state_begin + k];
            linear_damping := 1 / (1 + h * w.lin_damp[i]);
            angular_damping := 1 / (1 + h * w.ang_damp[i]);
            v := s.v * linear_damping + (w.force[i] * s.inv_m + gravity * w.grav_scale[i]) * h;
            spin := s.w * angular_damping + h * s.inv_i * w.torque[i];

            if dot(v, v) > max_speed * max_speed v = v * (max_speed / length(v));
            if spin > max_spin spin = max_spin;
            else if spin < -max_spin spin = -max_spin;

            s.v = v;
            s.w = spin;
        }

        if w.settings.enable_warm_starting {
            for k: 0..isl.joint_count - 1 warm_start_joint(*w.joints[w.island_joints[isl.joint_begin + k]], states);
            for k: 0..isl.contact_count - 1 warm_start_contact(*w.contact_constraints[isl.contact_begin + k], states);
        }

        for 0..iterations - 1 {
            for k: 0..isl.joint_count - 1 {
                solve_joint(*w.joints[w.island_joints[isl.joint_begin + k]], states, inv_h, true, h);
            }

            for k: 0..isl.contact_count - 1 {
                solve_contact(*w.contact_constraints[isl.contact_begin + k], states, inv_h, true, push_velocity, slop);
            }
        }

        // Integrate positions (ghost copies of kinematic bodies move too).
        for k: isl.state_begin..isl.state_begin + isl.state_count - 1 {
            s := *states[k];
            s.dp = s.dp + s.v * h;
            if s.w != 0 s.dq = rot_integrate(s.dq, h * s.w);
        }

        for 0..relaxations - 1 {
            for k: 0..isl.joint_count - 1 {
                solve_joint(*w.joints[w.island_joints[isl.joint_begin + k]], states, inv_h, false, h);
            }

            for k: 0..isl.contact_count - 1 {
                solve_contact(*w.contact_constraints[isl.contact_begin + k], states, inv_h, false, push_velocity, slop);
            }
        }
    }

    threshold := w.settings.restitution_threshold;

    for k: 0..isl.contact_count - 1 {
        apply_restitution(*w.contact_constraints[isl.contact_begin + k], states, threshold);
    }

    for k: 0..isl.contact_count - 1 {
        cc := *w.contact_constraints[isl.contact_begin + k];
        c := *w.contacts[w.island_contacts[isl.contact_begin + k]];

        for p: 0..cc.count - 1 {
            c.manifold.points[p].normal_impulse = cc.points[p].normal_impulse;
            c.manifold.points[p].tangent_impulse = cc.points[p].tangent_impulse;
            c.manifold.points[p].max_normal_impulse = cc.points[p].max_normal_impulse;
        }
    }

    for k: 0..isl.body_count - 1 {
        i := w.island_bodies[isl.body_begin + k];
        s := states[isl.state_begin + k];

        w.vel[i] = s.v;
        w.ang_vel[i] = s.w;
        w.pos[i] = w.pos[i] + s.dp;
        w.rot[i] = rot_normalize(rot_mul(s.dq, w.rot[i]));
    }
}

// Builds a contact's constraint: anchors, effective masses and warm-start impulses.
prepare_contact :: (
    w: *World2D,
    c: *Contact2D,
    cc: *Contact_Constraint,
    sa: *Body_State,
    sb: *Body_State,
    soft: Softness,
    static_soft: Softness
) {
    m := c.manifold;

    cc.count = m.count;
    cc.normal = m.normal;
    cc.friction = c.friction;
    cc.restitution = c.restitution;
    cc.softness = ifx sa.inv_m == 0 || sb.inv_m == 0 then static_soft else soft;

    ma := sa.inv_m;
    ia := sa.inv_i;
    mb := sb.inv_m;
    ib := sb.inv_i;
    normal := m.normal;
    tangent := perp_right(normal);
    warm := w.settings.enable_warm_starting;

    for k: 0..m.count - 1 {
        mp := m.points[k];
        cp := *cc.points[k];
        ra := mp.anchor_a;
        rb := mp.anchor_b;

        cp.anchor_a = ra;
        cp.anchor_b = rb;
        cp.adjusted_separation = mp.separation - dot(rb - ra, normal);
        cp.normal_impulse = ifx warm then mp.normal_impulse else 0;
        cp.tangent_impulse = ifx warm then mp.tangent_impulse else 0;
        cp.max_normal_impulse = 0;

        rna := det2(ra, normal);
        rnb := det2(rb, normal);
        kn := ma + mb + ia * rna * rna + ib * rnb * rnb;

        cp.normal_mass = ifx kn > 0 then 1 / kn else 0;

        rta := det2(ra, tangent);
        rtb := det2(rb, tangent);
        kt := ma + mb + ia * rta * rta + ib * rtb * rtb;

        cp.tangent_mass = ifx kt > 0 then 1 / kt else 0;

        va := sa.v + cross_sv(sa.w, ra);
        vb := sb.v + cross_sv(sb.w, rb);

        cp.relative_velocity = dot(normal, vb - va);
    }
}

warm_start_contact :: (cc: *Contact_Constraint, states: *Body_State) {
    sa := *states[cc.sa];
    sb := *states[cc.sb];
    normal := cc.normal;
    tangent := perp_right(normal);

    for k: 0..cc.count - 1 {
        cp := *cc.points[k];
        p := normal * cp.normal_impulse + tangent * cp.tangent_impulse;

        sa.w -= sa.inv_i * det2(cp.anchor_a, p);
        sa.v = sa.v - p * sa.inv_m;
        sb.w += sb.inv_i * det2(cp.anchor_b, p);
        sb.v = sb.v + p * sb.inv_m;
    }
}

solve_contact :: (
    cc: *Contact_Constraint,
    states: *Body_State,
    inv_h: float,
    use_bias: bool,
    push_velocity: float,
    slop: float
) {
    sa := *states[cc.sa];
    sb := *states[cc.sb];
    ma := sa.inv_m;
    ia := sa.inv_i;
    mb := sb.inv_m;
    ib := sb.inv_i;

    va := sa.v;
    wa := sa.w;
    vb := sb.v;
    wb := sb.w;
    normal := cc.normal;
    tangent := perp_right(normal);
    soft := cc.softness;

    // Friction first: it is the less important constraint, so it is solved against the normal
    // impulses of the previous iteration and then overridden by the normal solve.
    for k: 0..cc.count - 1 {
        cp := *cc.points[k];
        ra := cp.anchor_a;
        rb := cp.anchor_b;

        dv := vb + cross_sv(wb, rb) - va - cross_sv(wa, ra);
        vt := dot(dv, tangent);
        impulse := -cp.tangent_mass * vt;
        max_friction := cc.friction * cp.normal_impulse;
        new_impulse := clamp(cp.tangent_impulse + impulse, -max_friction, max_friction);

        impulse = new_impulse - cp.tangent_impulse;
        cp.tangent_impulse = new_impulse;

        p := tangent * impulse;

        va = va - p * ma;
        wa -= ia * det2(ra, p);
        vb = vb + p * mb;
        wb += ib * det2(rb, p);
    }

    for k: 0..cc.count - 1 {
        cp := *cc.points[k];
        ra := cp.anchor_a;
        rb := cp.anchor_b;

        // Current separation from the bodies' motion since the step began.
        pra := rot_apply(sa.dq, ra);
        prb := rot_apply(sb.dq, rb);
        d := (sb.dp - sa.dp) + (prb - pra);
        s := dot(d, normal) + cp.adjusted_separation;

        bias: float = 0;
        mass_scale: float = 1;
        impulse_scale: float = 0;

        if s > 0 {
            bias = s * inv_h;
        } else if use_bias {
            bias = max(soft.bias_rate * (s + slop), -push_velocity);
            mass_scale = soft.mass_scale;
            impulse_scale = soft.impulse_scale;
        }

        dv := vb + cross_sv(wb, rb) - va - cross_sv(wa, ra);
        vn := dot(dv, normal);
        impulse := -cp.normal_mass * mass_scale * (vn + bias) - impulse_scale * cp.normal_impulse;
        new_impulse := max(cp.normal_impulse + impulse, 0);

        impulse = new_impulse - cp.normal_impulse;
        cp.normal_impulse = new_impulse;
        cp.max_normal_impulse = max(cp.max_normal_impulse, impulse);

        p := normal * impulse;

        va = va - p * ma;
        wa -= ia * det2(ra, p);
        vb = vb + p * mb;
        wb += ib * det2(rb, p);
    }

    sa.v = va;
    sa.w = wa;
    sb.v = vb;
    sb.w = wb;
}

// Bounces: after the last sub-step, pushes bodies apart so they leave with the restitution
// fraction of the speed they arrived with.
apply_restitution :: (cc: *Contact_Constraint, states: *Body_State, threshold: float) {
    if cc.restitution == 0 return;

    sa := *states[cc.sa];
    sb := *states[cc.sb];
    normal := cc.normal;

    for k: 0..cc.count - 1 {
        cp := *cc.points[k];
        if cp.relative_velocity > -threshold || cp.max_normal_impulse == 0 continue;

        ra := cp.anchor_a;
        rb := cp.anchor_b;
        dv := sb.v + cross_sv(sb.w, rb) - sa.v - cross_sv(sa.w, ra);
        vn := dot(dv, normal);
        impulse := -cp.normal_mass * (vn + cc.restitution * cp.relative_velocity);
        new_impulse := max(cp.normal_impulse + impulse, 0);

        impulse = new_impulse - cp.normal_impulse;
        cp.normal_impulse = new_impulse;
        cp.max_normal_impulse = max(cp.max_normal_impulse, impulse);

        p := normal * impulse;

        sa.v = sa.v - p * sa.inv_m;
        sa.w -= sa.inv_i * det2(ra, p);
        sb.v = sb.v + p * sb.inv_m;
        sb.w += sb.inv_i * det2(rb, p);
    }
}
