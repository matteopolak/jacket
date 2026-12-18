// Continuous collision: the time of impact between a moving convex shape and a fixed one by
// conservative advancement, and its two users, bullet bodies and shape casts.
//
// Conservative advancement moves the shape forward by the distance it is from the other shape
// divided by the fastest the shapes can approach each other, which can never skip over a contact,
// and repeats until the gap closes. It needs only the GJK distance query.

#scope_module

// The result of sweeping a shape against a fixed one.
Sweep_Result :: struct {
    // 0 to 1 along the motion; 1 means the shapes never meet.
    fraction: float = 1;

    // The surface gap at the start (negative when the shapes overlapped).
    initial_gap: float;

    // Closest points at the moment of impact, on the moving and the fixed shape.
    point_a: Vec2;
    point_b: Vec2;
}

// Moves `a` from `xa0` to `xa1` (straight-line position, rotation blended) and finds the first
// fraction at which its surface comes within `target` of the fixed shape `b` at `xb`, while
// approaching it. `extent_a` is the largest distance from `a`'s origin to any of its points.
//
// The gap between two convex shapes moved in a straight line is a convex function of time, so
// the rate it can shrink at is bounded by the motion towards the closest point plus how fast
// rotation swings the farthest point. Advancing by gap divided by that rate never skips a
// contact, and a shape touching another but moving away or sliding is not a hit.
sweep_against :: (
    a: *Poly2D,
    xa0: Xf2D,
    xa1: Xf2D,
    extent_a: float,
    b: *Poly2D,
    xb: Xf2D,
    target: float
) -> Sweep_Result {
    out: Sweep_Result;
    total_radius := a.radius + b.radius;
    threshold := max(target * 1.25, target + 0.0001);

    dp := xa1.p - xa0.p;
    turn := abs(rot_angle(rot_mul_inv(xa0.q, xa1.q)));
    spin := turn * extent_a;

    t: float = 0;

    for iteration: 0..29 {
        xa := Xf2D.{ mix(xa0.p, xa1.p, t), rot_nlerp(xa0.q, xa1.q, t) };
        g := gjk_distance(a, xa, b, xb);
        gap := g.distance - total_radius;

        if iteration == 0 out.initial_gap = gap;

        approach := length(dp);
        if g.distance > 0 approach = max(0, -dot(dp, unit2(g.point_a - g.point_b)));

        rate := approach + spin;

        if gap <= threshold {
            if g.distance == 0 || rate > 0.000001 {
                out.fraction = t;
                out.point_a = g.point_a;
                out.point_b = g.point_b;
            }

            return out;
        }

        if rate <= 0.000001 return out;

        t += (gap - target) / rate;
        if t >= 1 return out;
    }

    // Did not converge: report the last position tried as the impact.
    out.fraction = t;

    return out;
}

// Stops bullet bodies at the first static shape their path crosses this step.
solve_continuous :: (w: *World2D) {
    if !w.settings.enable_continuous return;

    slop := w.settings.linear_slop;

    for i: 0..w.pos.count - 1 {
        if !is_solved(w, cast(s32) i) || (w.flags[i] & BODY_BULLET) == 0 continue;
        if w.shape[i].kind == .CHAIN continue;

        poly := w.shape[i].poly;
        extent := w.shape[i].extent;
        xf0 := Xf2D.{ w.pos_start[i], w.rot_start[i] };
        xf1 := Xf2D.{ w.pos[i], w.rot[i] };
        box := merge(poly_aabb(*poly, xf0), poly_aabb(*poly, xf1));

        if length_squared(xf1.p - xf0.p) < slop * slop continue;

        query_tree(w, box);

        best: float = 1;

        for proxy: w.query_buf {
            j := w.slot_dense[w.proxies[proxy].slot];
            if j == i || w.kind[j] != .STATIC continue;

            sj := *w.shape[j];
            if sj.sensor || sj.one_way continue;
            if (sj.layer & w.shape[i].mask) == 0 || (w.shape[i].layer & sj.mask) == 0 continue;

            other := shape_child_poly(w, xx j, w.proxies[proxy].child);
            xj := body_xf(w, xx j);

            if sj.one_sided && !on_open_side(*other, xj, xf0.p) continue;

            w.stats.ccd_tests += 1;
            r := sweep_against(*poly, xf0, xf1, extent, *other, xj, slop);
            if r.initial_gap <= slop * 1.25 continue;
            if r.fraction < best best = r.fraction;
        }

        if best < 1 {
            w.pos[i] = mix(xf0.p, xf1.p, best);
            w.rot[i] = rot_nlerp(xf0.q, xf1.q, best);
        }
    }
}
