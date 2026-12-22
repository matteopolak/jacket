// Joints: creation, queries and the soft-constraint solvers for revolute, prismatic, distance,
// weld and mouse joints.
//
// Each solver works on the island's private body copies (`Body_State`). The constraint error is
// measured from the motion since the step began (`dp`, `dq`) plus the anchors' values at the start
// of the step, so positional drift is corrected smoothly across sub-steps.

#scope_export

// A revolute (pin) joint between bodies `a` and `b` at a world-space anchor. Edit the returned
// definition (limits, motor) before passing it to [add_joint].
//
// ```jai
// world := create_world();
// defer close_world(world);
// ground := add_body(world, .{ kind = .STATIC }, box_shape(1, 1));
// arm := add_body(world, .{ position = Vec2.{ 2, 0 } }, box_shape(2, 0.2));
// def := revolute_joint_def(world, ground, arm, Vec2.{ 0, 0 });
// def.enable_limit = true;
// def.lower = -0.5;
// def.upper = 0.5;
// joint := add_joint(world, def);
// assert(is_joint_valid(world, joint));
// ```
revolute_joint_def :: (w: *World2D, a: Body2D_Id, b: Body2D_Id, anchor: Vec2) -> Joint_Def2D {
    def := Joint_Def2D.{ kind = .REVOLUTE, body_a = a, body_b = b };
    def.local_anchor_a = body_local_point(w, a, anchor);
    def.local_anchor_b = body_local_point(w, b, anchor);
    def.reference_angle = relative_angle(w, a, b);

    return def;
}

// A prismatic (slider) joint: body `b` slides along `axis` (a world-space direction) through
// `anchor`, relative to body `a`, and cannot rotate relative to it.
prismatic_joint_def :: (w: *World2D, a: Body2D_Id, b: Body2D_Id, anchor: Vec2, axis: Vec2) -> Joint_Def2D {
    def := Joint_Def2D.{ kind = .PRISMATIC, body_a = a, body_b = b };
    def.local_anchor_a = body_local_point(w, a, anchor);
    def.local_anchor_b = body_local_point(w, b, anchor);
    def.local_axis_a = unit2(rot_apply_inv(body_rotation(w, a), axis));
    def.reference_angle = relative_angle(w, a, b);

    return def;
}

// A distance joint between a world point on each body, as long as they are apart now. Set
// `min_length`/`max_length` for a rope, or `enable_spring` with `hertz` for a spring.
distance_joint_def :: (w: *World2D, a: Body2D_Id, b: Body2D_Id, anchor_a: Vec2, anchor_b: Vec2) -> Joint_Def2D {
    def := Joint_Def2D.{ kind = .DISTANCE, body_a = a, body_b = b };
    def.local_anchor_a = body_local_point(w, a, anchor_a);
    def.local_anchor_b = body_local_point(w, b, anchor_b);
    len := length(anchor_b - anchor_a);

    def.length = len;
    def.min_length = len;
    def.max_length = len;

    return def;
}

// A weld joint that glues `b` to `a` at a world-space anchor. A `hertz` above zero makes it a
// soft, springy weld.
weld_joint_def :: (w: *World2D, a: Body2D_Id, b: Body2D_Id, anchor: Vec2) -> Joint_Def2D {
    def := Joint_Def2D.{ kind = .WELD, body_a = a, body_b = b };
    def.local_anchor_a = body_local_point(w, a, anchor);
    def.local_anchor_b = body_local_point(w, b, anchor);
    def.reference_angle = relative_angle(w, a, b);

    return def;
}

// A mouse joint that drags the point of `body` that is at `target` now towards the target, like
// holding it with a spring. Move the target each frame with [set_mouse_target].
mouse_joint_def :: (w: *World2D, body: Body2D_Id, target: Vec2) -> Joint_Def2D {
    def := Joint_Def2D.{ kind = .MOUSE, body_b = body };
    def.local_anchor_b = body_local_point(w, body, target);
    def.target = target;
    def.hertz = 5;
    def.damping_ratio = 0.7;
    def.max_force = 1000 * max(body_mass(w, body), 1);

    return def;
}

// The angle of body `b` minus the angle of body `a`.
relative_angle :: (w: *World2D, a: Body2D_Id, b: Body2D_Id) -> float {
    return rot_angle(rot_mul_inv(body_rotation(w, a), body_rotation(w, b)));
}

// Adds a joint and returns its handle, or the zero handle when a body it needs is missing.
add_joint :: (w: *World2D, def: Joint_Def2D) -> Joint2D_Id {
    ia := dense_of(w, def.body_a);
    ib := dense_of(w, def.body_b);

    if ib < 0 return .{};
    if def.kind != .MOUSE && ia < 0 return .{};

    j: Joint2D;
    j.alive = true;
    j.def = def;
    j.slot_a = ifx ia >= 0 then w.body_slot[ia] else -1;
    j.slot_b = w.body_slot[ib];

    index: s32;

    if w.free_joints.count > 0 {
        index = w.free_joints[w.free_joints.count - 1];
        w.free_joints.count -= 1;
        j.generation = w.joints[index].generation;
        w.joints[index] = j;
    } else {
        index = cast(s32) w.joints.count;
        push(*w.joints, j, w.alloc);
    }

    if ia >= 0 wake_body(w, ia);

    wake_body(w, ib);

    return .{ cast(u32) index, w.joints[index].generation };
}

// Destroys a joint. Stale handles are ignored.
destroy_joint :: (w: *World2D, id: Joint2D_Id) {
    if !is_joint_valid(w, id) return;

    destroy_joint_at(w, xx id.index);
}

// Whether the handle names a living joint.
is_joint_valid :: (w: *World2D, id: Joint2D_Id) -> bool {
    if id.index >= cast(u32) w.joints.count return false;

    return w.joints[id.index].alive && w.joints[id.index].generation == id.generation;
}

// The joint's definition, to change limits, motor and spring settings while the world runs, or
// null for a stale handle. The joint's bodies are woken by [wake_joint_bodies].
joint_def :: (w: *World2D, id: Joint2D_Id) -> *Joint_Def2D {
    if !is_joint_valid(w, id) return null;

    return *w.joints[id.index].def;
}

// Wakes both bodies of a joint, for use after changing its definition.
wake_joint_bodies :: (w: *World2D, id: Joint2D_Id) {
    if !is_joint_valid(w, id) return;

    j := *w.joints[id.index];
    ia := joint_dense(w, j.slot_a);
    ib := joint_dense(w, j.slot_b);

    if ia >= 0 wake_body(w, ia);
    if ib >= 0 wake_body(w, ib);
}

// A revolute joint's angle in radians (angle of B minus angle of A minus the reference angle).
joint_angle :: (w: *World2D, id: Joint2D_Id) -> float {
    if !is_joint_valid(w, id) return 0;

    j := *w.joints[id.index];
    ia := joint_dense(w, j.slot_a);
    ib := joint_dense(w, j.slot_b);

    if ia < 0 || ib < 0 return 0;

    rel := rot_mul_inv(w.rot[ia], w.rot[ib]);
    e := rot_mul_inv(rot2(j.def.reference_angle), rel);

    return rot_angle(e);
}

// A prismatic joint's translation along its axis, in meters.
joint_translation :: (w: *World2D, id: Joint2D_Id) -> float {
    if !is_joint_valid(w, id) return 0;

    j := *w.joints[id.index];
    ia := joint_dense(w, j.slot_a);
    ib := joint_dense(w, j.slot_b);

    if ia < 0 || ib < 0 return 0;

    pa := w.pos[ia] + rot_apply(w.rot[ia], j.def.local_anchor_a - w.local_center[ia]);
    pb := w.pos[ib] + rot_apply(w.rot[ib], j.def.local_anchor_b - w.local_center[ib]);
    axis := rot_apply(w.rot[ia], j.def.local_axis_a);

    return dot(pb - pa, axis);
}

// A distance joint's current length.
joint_length :: (w: *World2D, id: Joint2D_Id) -> float {
    if !is_joint_valid(w, id) return 0;

    j := *w.joints[id.index];
    ia := joint_dense(w, j.slot_a);
    ib := joint_dense(w, j.slot_b);

    if ia < 0 || ib < 0 return 0;

    pa := w.pos[ia] + rot_apply(w.rot[ia], j.def.local_anchor_a - w.local_center[ia]);
    pb := w.pos[ib] + rot_apply(w.rot[ib], j.def.local_anchor_b - w.local_center[ib]);

    return length(pb - pa);
}

// Moves a mouse joint's target and wakes the body it drags.
set_mouse_target :: (w: *World2D, id: Joint2D_Id, target: Vec2) {
    if !is_joint_valid(w, id) return;

    w.joints[id.index].def.target = target;
    wake_joint_bodies(w, id);
}

#scope_module

destroy_joint_at :: (w: *World2D, index: s32) {
    j := *w.joints[index];
    ia := joint_dense(w, j.slot_a);
    ib := joint_dense(w, j.slot_b);

    if ia >= 0 wake_body(w, ia);
    if ib >= 0 wake_body(w, ib);

    retire := j.generation >= w.generation_limit;
    gen := ifx retire then j.generation else j.generation + 1;

    j.* = .{};
    j.generation = gen;
    if !retire push(*w.free_joints, index, w.alloc);
}

// Solves a 2x2 system `[k11 k12; k12 k22] x = b`.
solve22 :: (k11: float, k12: float, k22: float, b: Vec2) -> Vec2 {
    det := k11 * k22 - k12 * k12;
    if det != 0 det = 1 / det;

    return .{ det * (k22 * b.x - k12 * b.y), det * (k11 * b.y - k12 * b.x) };
}

// Computes a joint's per-step values from the bodies' state at the start of the step.
prepare_joint :: (w: *World2D, j: *Joint2D, ia: s32, ib: s32, states: *Body_State, soft: Softness, h: float) {
    d := *j.def;

    j.soft_bias_rate = soft.bias_rate;
    j.soft_mass_scale = soft.mass_scale;
    j.soft_impulse_scale = soft.impulse_scale;

    if ia >= 0 {
        j.anchor_a = rot_apply(w.rot[ia], d.local_anchor_a - w.local_center[ia]);
        j.qa0 = w.rot[ia];
        j.axis0 = rot_apply(w.rot[ia], d.local_axis_a);
    }

    j.anchor_b = rot_apply(w.rot[ib], d.local_anchor_b - w.local_center[ib]);
    j.qb0 = w.rot[ib];
    j.ref_rot = rot2(d.reference_angle);

    if d.kind == .MOUSE {
        j.delta_center = w.pos[ib];
    } else {
        j.delta_center = w.pos[ib] - w.pos[ia];
    }

    sa := ifx j.sa >= 0 then states[j.sa] else Body_State.{};
    sb := states[j.sb];

    j.mass_a = sa.inv_m;
    j.mass_b = sb.inv_m;
    j.inertia_a = sa.inv_i;
    j.inertia_b = sb.inv_i;

    k := sa.inv_i + sb.inv_i;

    j.axial_mass = ifx k > 0 then 1 / k else 0;

    if !w.settings.enable_warm_starting {
        j.linear_impulse = .{};
        j.angular_impulse = 0;
        j.motor_impulse = 0;
        j.lower_impulse = 0;
        j.upper_impulse = 0;
        j.spring_impulse = 0;
        j.axial_impulse = 0;
    }
}

// The motion-corrected values every solver needs: both bodies, anchors rotated to now, and the
// separation of the anchors.
Joint_Frame :: struct {
    sa: *Body_State;
    sb: *Body_State;
    ra: Vec2;
    rb: Vec2;
    d: Vec2;
}

joint_frame :: (j: *Joint2D, states: *Body_State) -> Joint_Frame {
    f: Joint_Frame;
    f.sb = *states[j.sb];
    f.rb = rot_apply(f.sb.dq, j.anchor_b);

    if j.sa >= 0 {
        f.sa = *states[j.sa];
        f.ra = rot_apply(f.sa.dq, j.anchor_a);
        f.d = (f.sb.dp - f.sa.dp) + j.delta_center + (f.rb - f.ra);
    }

    return f;
}

// Applies a linear impulse `p` at anchors `ra` and `rb` (to A negated).
apply_point_impulse :: (sa: *Body_State, sb: *Body_State, ra: Vec2, rb: Vec2, p: Vec2) {
    sa.v = sa.v - p * sa.inv_m;
    sa.w -= sa.inv_i * det2(ra, p);
    sb.v = sb.v + p * sb.inv_m;
    sb.w += sb.inv_i * det2(rb, p);
}

// The angle error of B relative to A, measured against the reference angle, as a small-angle sine.
joint_angle_error :: (j: *Joint2D, f: Joint_Frame) -> Rot2 {
    qa := rot_mul(f.sa.dq, j.qa0);
    qb := rot_mul(f.sb.dq, j.qb0);

    return rot_mul_inv(j.ref_rot, rot_mul_inv(qa, qb));
}

warm_start_joint :: (j: *Joint2D, states: *Body_State) {
    f := joint_frame(j, states);
    kind := j.def.kind;

    if kind == {
        case .REVOLUTE;
            axial := j.motor_impulse + j.lower_impulse - j.upper_impulse;

            f.sa.w -= f.sa.inv_i * axial;
            f.sb.w += f.sb.inv_i * axial;
            apply_point_impulse(f.sa, f.sb, f.ra, f.rb, j.linear_impulse);
        case .WELD;
            f.sa.w -= f.sa.inv_i * j.angular_impulse;
            f.sb.w += f.sb.inv_i * j.angular_impulse;
            apply_point_impulse(f.sa, f.sb, f.ra, f.rb, j.linear_impulse);
        case .PRISMATIC;
            axis := rot_apply(f.sa.dq, j.axis0);
            perp := perp_left(axis);
            a1 := det2(f.d + f.ra, axis);
            a2 := det2(f.rb, axis);
            s1 := det2(f.d + f.ra, perp);
            s2 := det2(f.rb, perp);
            axial := j.motor_impulse + j.lower_impulse - j.upper_impulse;
            p := axis * axial + perp * j.linear_impulse.x;
            la := axial * a1 + j.linear_impulse.x * s1 + j.linear_impulse.y;
            lb := axial * a2 + j.linear_impulse.x * s2 + j.linear_impulse.y;

            f.sa.v = f.sa.v - p * f.sa.inv_m;
            f.sa.w -= f.sa.inv_i * la;
            f.sb.v = f.sb.v + p * f.sb.inv_m;
            f.sb.w += f.sb.inv_i * lb;
        case .DISTANCE;
            axis := unit2(f.d);
            axial := j.axial_impulse + j.lower_impulse - j.upper_impulse;

            apply_point_impulse(f.sa, f.sb, f.ra, f.rb, axis * axial);
        case .MOUSE;
            sb := f.sb;
            sb.v = sb.v + j.linear_impulse * sb.inv_m;
            sb.w += sb.inv_i * det2(f.rb, j.linear_impulse);
    }
}

solve_joint :: (j: *Joint2D, states: *Body_State, inv_h: float, use_bias: bool, h: float) {
    f := joint_frame(j, states);
    kind := j.def.kind;

    if kind == {
        case .REVOLUTE; solve_revolute(j, f, inv_h, use_bias, h);
        case .WELD; solve_weld(j, f, use_bias, h);
        case .PRISMATIC; solve_prismatic(j, f, inv_h, use_bias, h);
        case .DISTANCE; solve_distance(j, f, inv_h, use_bias, h);
        case .MOUSE; solve_mouse(j, f, h);
    }
}

// The soft constraint's (bias, mass scale, impulse scale) for the joint's own softness.
joint_softness :: (j: *Joint2D, use_bias: bool) -> bias_rate: float, mass_scale: float, impulse_scale: float {
    if !use_bias return 0, 1, 0;

    return j.soft_bias_rate, j.soft_mass_scale, j.soft_impulse_scale;
}

// The point constraint shared by revolute and weld joints.
solve_point_constraint :: (
    j: *Joint2D,
    f: Joint_Frame,
    bias_rate: float,
    mass_scale: float,
    impulse_scale: float,
    use_bias: bool
) {
    sa := f.sa;
    sb := f.sb;
    ra := f.ra;
    rb := f.rb;

    cdot := (sb.v + cross_sv(sb.w, rb)) - (sa.v + cross_sv(sa.w, ra));
    bias: Vec2;
    ms: float = 1;
    is: float = 0;

    if use_bias {
        bias = f.d * bias_rate;
        ms = mass_scale;
        is = impulse_scale;
    }

    ma := sa.inv_m;
    mb := sb.inv_m;
    ia := sa.inv_i;
    ib := sb.inv_i;
    k11 := ma + mb + ra.y * ra.y * ia + rb.y * rb.y * ib;
    k12 := -ra.y * ra.x * ia - rb.y * rb.x * ib;
    k22 := ma + mb + ra.x * ra.x * ia + rb.x * rb.x * ib;
    b := solve22(k11, k12, k22, cdot + bias);

    impulse := Vec2.{ -ms * b.x - is * j.linear_impulse.x, -ms * b.y - is * j.linear_impulse.y };

    j.linear_impulse = j.linear_impulse + impulse;
    apply_point_impulse(sa, sb, ra, rb, impulse);
}

solve_revolute :: (j: *Joint2D, f: Joint_Frame, inv_h: float, use_bias: bool, h: float) {
    d := *j.def;
    sa := f.sa;
    sb := f.sb;
    bias_rate, mass_scale, impulse_scale := joint_softness(j, use_bias);

    if d.enable_motor {
        cdot := sb.w - sa.w - d.motor_speed;
        impulse := -j.axial_mass * cdot;
        max_impulse := h * d.max_motor;
        new_impulse := clamp(j.motor_impulse + impulse, -max_impulse, max_impulse);

        impulse = new_impulse - j.motor_impulse;
        j.motor_impulse = new_impulse;
        sa.w -= sa.inv_i * impulse;
        sb.w += sb.inv_i * impulse;
    }

    if d.enable_limit {
        e := joint_angle_error(j, f);
        angle := datan2(e.s, e.c);

        // Lower limit.
        {
            c := angle - d.lower;
            bias: float = 0;
            ms: float = 1;
            is: float = 0;

            if c > 0 {
                bias = c * inv_h;
            } else if use_bias {
                bias = bias_rate * c;
                ms = mass_scale;
                is = impulse_scale;
            }

            cdot := sb.w - sa.w;
            impulse := -j.axial_mass * ms * (cdot + bias) - is * j.lower_impulse;
            new_impulse := max(j.lower_impulse + impulse, 0);

            impulse = new_impulse - j.lower_impulse;
            j.lower_impulse = new_impulse;
            sa.w -= sa.inv_i * impulse;
            sb.w += sb.inv_i * impulse;
        }

        // Upper limit.
        {
            c := d.upper - angle;
            bias: float = 0;
            ms: float = 1;
            is: float = 0;

            if c > 0 {
                bias = c * inv_h;
            } else if use_bias {
                bias = bias_rate * c;
                ms = mass_scale;
                is = impulse_scale;
            }

            cdot := sa.w - sb.w;
            impulse := -j.axial_mass * ms * (cdot + bias) - is * j.upper_impulse;
            new_impulse := max(j.upper_impulse + impulse, 0);

            impulse = new_impulse - j.upper_impulse;
            j.upper_impulse = new_impulse;
            sa.w += sa.inv_i * impulse;
            sb.w -= sb.inv_i * impulse;
        }
    }

    solve_point_constraint(j, f, bias_rate, mass_scale, impulse_scale, use_bias);
}

solve_weld :: (j: *Joint2D, f: Joint_Frame, use_bias: bool, h: float) {
    d := *j.def;
    sa := f.sa;
    sb := f.sb;
    bias_rate, mass_scale, impulse_scale := joint_softness(j, use_bias);

    if d.hertz > 0 {
        soft := make_soft(d.hertz, d.damping_ratio, h);

        bias_rate = soft.bias_rate;
        mass_scale = soft.mass_scale;
        impulse_scale = soft.impulse_scale;

        if !use_bias {
            bias_rate = 0;
            mass_scale = 1;
            impulse_scale = 0;
        }
    }

    {
        e := joint_angle_error(j, f);
        bias: float = 0;
        ms: float = 1;
        is: float = 0;

        if use_bias {
            bias = bias_rate * e.s;
            ms = mass_scale;
            is = impulse_scale;
        }

        cdot := sb.w - sa.w;
        impulse := -j.axial_mass * ms * (cdot + bias) - is * j.angular_impulse;

        j.angular_impulse += impulse;
        sa.w -= sa.inv_i * impulse;
        sb.w += sb.inv_i * impulse;
    }

    solve_point_constraint(j, f, bias_rate, mass_scale, impulse_scale, use_bias);
}

solve_prismatic :: (j: *Joint2D, f: Joint_Frame, inv_h: float, use_bias: bool, h: float) {
    d := *j.def;
    sa := f.sa;
    sb := f.sb;
    bias_rate, mass_scale, impulse_scale := joint_softness(j, use_bias);

    axis := rot_apply(sa.dq, j.axis0);
    translation := dot(axis, f.d);
    a1 := det2(f.d + f.ra, axis);
    a2 := det2(f.rb, axis);
    k := sa.inv_m + sb.inv_m + sa.inv_i * a1 * a1 + sb.inv_i * a2 * a2;
    axial_mass := ifx k > 0 then 1 / k else 0;

    if d.enable_motor {
        cdot := dot(axis, sb.v - sa.v) + a2 * sb.w - a1 * sa.w;
        impulse := axial_mass * (d.motor_speed - cdot);
        max_impulse := h * d.max_motor;
        new_impulse := clamp(j.motor_impulse + impulse, -max_impulse, max_impulse);

        impulse = new_impulse - j.motor_impulse;
        j.motor_impulse = new_impulse;

        p := axis * impulse;

        sa.v = sa.v - p * sa.inv_m;
        sa.w -= sa.inv_i * impulse * a1;
        sb.v = sb.v + p * sb.inv_m;
        sb.w += sb.inv_i * impulse * a2;
    }

    if d.enable_limit {
        // Lower limit.
        {
            c := translation - d.lower;
            bias: float = 0;
            ms: float = 1;
            is: float = 0;

            if c > 0 {
                bias = c * inv_h;
            } else if use_bias {
                bias = bias_rate * c;
                ms = mass_scale;
                is = impulse_scale;
            }

            old_impulse := j.lower_impulse;
            cdot := dot(axis, sb.v - sa.v) + a2 * sb.w - a1 * sa.w;
            impulse := -axial_mass * ms * (cdot + bias) - is * old_impulse;

            j.lower_impulse = max(old_impulse + impulse, 0);
            impulse = j.lower_impulse - old_impulse;

            p := axis * impulse;

            sa.v = sa.v - p * sa.inv_m;
            sa.w -= sa.inv_i * impulse * a1;
            sb.v = sb.v + p * sb.inv_m;
            sb.w += sb.inv_i * impulse * a2;
        }

        // Upper limit.
        {
            c := d.upper - translation;
            bias: float = 0;
            ms: float = 1;
            is: float = 0;

            if c > 0 {
                bias = c * inv_h;
            } else if use_bias {
                bias = bias_rate * c;
                ms = mass_scale;
                is = impulse_scale;
            }

            old_impulse := j.upper_impulse;
            cdot := dot(axis, sa.v - sb.v) + a1 * sa.w - a2 * sb.w;
            impulse := -axial_mass * ms * (cdot + bias) - is * old_impulse;

            j.upper_impulse = max(old_impulse + impulse, 0);
            impulse = j.upper_impulse - old_impulse;

            p := axis * impulse;

            sa.v = sa.v + p * sa.inv_m;
            sa.w += sa.inv_i * impulse * a1;
            sb.v = sb.v - p * sb.inv_m;
            sb.w -= sb.inv_i * impulse * a2;
        }
    }

    // Keep B on the axis and keep the relative angle.
    {
        perp := perp_left(axis);
        s1 := det2(f.d + f.ra, perp);
        s2 := det2(f.rb, perp);

        e := joint_angle_error(j, f);
        cdot := Vec2.{ dot(perp, sb.v - sa.v) + s2 * sb.w - s1 * sa.w, sb.w - sa.w };
        bias: Vec2;
        ms: float = 1;
        is: float = 0;

        if use_bias {
            bias = Vec2.{ dot(perp, f.d), e.s } * bias_rate;
            ms = mass_scale;
            is = impulse_scale;
        }

        k11 := sa.inv_m + sb.inv_m + sa.inv_i * s1 * s1 + sb.inv_i * s2 * s2;
        k12 := sa.inv_i * s1 + sb.inv_i * s2;
        k22 := sa.inv_i + sb.inv_i;

        if k22 == 0 k22 = 1;

        b := solve22(k11, k12, k22, cdot + bias);
        impulse := Vec2.{ -ms * b.x - is * j.linear_impulse.x, -ms * b.y - is * j.linear_impulse.y };

        j.linear_impulse = j.linear_impulse + impulse;

        p := perp * impulse.x;
        la := impulse.x * s1 + impulse.y;
        lb := impulse.x * s2 + impulse.y;

        sa.v = sa.v - p * sa.inv_m;
        sa.w -= sa.inv_i * la;
        sb.v = sb.v + p * sb.inv_m;
        sb.w += sb.inv_i * lb;
    }
}

solve_distance :: (j: *Joint2D, f: Joint_Frame, inv_h: float, use_bias: bool, h: float) {
    d := *j.def;
    sa := f.sa;
    sb := f.sb;
    ra := f.ra;
    rb := f.rb;
    bias_rate, mass_scale, impulse_scale := joint_softness(j, use_bias);

    axis, len := split_length(f.d);

    if len == 0 axis = .{ 1, 0 };

    cra := det2(ra, axis);
    crb := det2(rb, axis);
    k := sa.inv_m + sb.inv_m + sa.inv_i * cra * cra + sb.inv_i * crb * crb;
    axial_mass := ifx k > 0 then 1 / k else 0;
    has_range := d.min_length < d.max_length;

    if d.enable_spring && d.hertz > 0 {
        soft := make_soft(d.hertz, d.damping_ratio, h);
        vr := sb.v + cross_sv(sb.w, rb) - sa.v - cross_sv(sa.w, ra);
        cdot := dot(axis, vr);
        c := len - d.length;
        bias := soft.bias_rate * c;
        impulse := -soft.mass_scale * axial_mass * (cdot + bias) - soft.impulse_scale * j.axial_impulse;

        j.axial_impulse += impulse;
        apply_point_impulse(sa, sb, ra, rb, axis * impulse);
    } else if !has_range {
        vr := sb.v + cross_sv(sb.w, rb) - sa.v - cross_sv(sa.w, ra);
        cdot := dot(axis, vr);
        c := len - d.length;
        bias: float = 0;
        ms: float = 1;
        is: float = 0;

        if use_bias {
            bias = bias_rate * c;
            ms = mass_scale;
            is = impulse_scale;
        }

        impulse := -ms * axial_mass * (cdot + bias) - is * j.axial_impulse;

        j.axial_impulse += impulse;
        apply_point_impulse(sa, sb, ra, rb, axis * impulse);
    }

    if has_range {
        // Lower limit: do not get shorter than `min_length`.
        {
            vr := sb.v + cross_sv(sb.w, rb) - sa.v - cross_sv(sa.w, ra);
            cdot := dot(axis, vr);
            c := len - d.min_length;
            bias: float = 0;
            ms: float = 1;
            is: float = 0;

            if c > 0 {
                bias = c * inv_h;
            } else if use_bias {
                bias = bias_rate * c;
                ms = mass_scale;
                is = impulse_scale;
            }

            impulse := -ms * axial_mass * (cdot + bias) - is * j.lower_impulse;
            new_impulse := max(0, j.lower_impulse + impulse);

            impulse = new_impulse - j.lower_impulse;
            j.lower_impulse = new_impulse;
            apply_point_impulse(sa, sb, ra, rb, axis * impulse);
        }

        // Upper limit: do not get longer than `max_length`.
        {
            vr := sa.v + cross_sv(sa.w, ra) - sb.v - cross_sv(sb.w, rb);
            cdot := dot(axis, vr);
            c := d.max_length - len;
            bias: float = 0;
            ms: float = 1;
            is: float = 0;

            if c > 0 {
                bias = c * inv_h;
            } else if use_bias {
                bias = bias_rate * c;
                ms = mass_scale;
                is = impulse_scale;
            }

            impulse := -ms * axial_mass * (cdot + bias) - is * j.upper_impulse;
            new_impulse := max(0, j.upper_impulse + impulse);

            impulse = new_impulse - j.upper_impulse;
            j.upper_impulse = new_impulse;
            apply_point_impulse(sa, sb, ra, rb, axis * -impulse);
        }
    }
}

// Spin damping (per second) a mouse joint puts on the body it drags.
MOUSE_SPIN_DAMPING :: 24.0;

// A mouse joint: a soft point constraint on body B alone, with a force limit.
solve_mouse :: (j: *Joint2D, f: Joint_Frame, h: float) {
    d := *j.def;
    sb := f.sb;
    rb := f.rb;
    soft := make_soft(d.hertz, d.damping_ratio, h);

    // Keep the dragged body from spinning wildly.
    sb.w *= (1 / (1 + h * MOUSE_SPIN_DAMPING));

    cdot := sb.v + cross_sv(sb.w, rb);
    c := j.delta_center + sb.dp + rb - d.target;
    bias := c * soft.bias_rate;

    mb := sb.inv_m;
    ib := sb.inv_i;
    k11 := mb + rb.y * rb.y * ib;
    k12 := -rb.y * rb.x * ib;
    k22 := mb + rb.x * rb.x * ib;
    b := solve22(k11, k12, k22, cdot + bias);

    impulse := Vec2.{
        -soft.mass_scale * b.x - soft.impulse_scale * j.linear_impulse.x,
        -soft.mass_scale * b.y - soft.impulse_scale * j.linear_impulse.y,
    };
    old := j.linear_impulse;
    total := old + impulse;
    max_impulse := h * d.max_force;

    if dot(total, total) > max_impulse * max_impulse total = total * (max_impulse / length(total));

    j.linear_impulse = total;
    impulse = total - old;

    sb.v = sb.v + impulse * mb;
    sb.w += ib * det2(rb, impulse);
}
