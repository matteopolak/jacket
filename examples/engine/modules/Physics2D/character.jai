// A platformer character controller. It is not a rigid body: it moves a shape through the world
// by collide-and-slide, casting the shape along the intended motion, stopping at what it hits and
// sliding along the surface. It reports whether it stands on ground (and on what), handles slopes
// up to a limit and one-way platforms, and sticks to ground when walking down slopes.

#scope_export

// A character. Fill in `shape`, `position` and the settings you want to change, then call
// [move_character] each step with the motion to attempt.
//
// ```jai
// world := create_world();
// defer close_world(world);
// add_body(world, .{ kind = .STATIC }, box_shape(10, 0.5));
// hero := Character2D.{ shape = capsule_shape(Vec2.{ 0, -0.3 }, Vec2.{ 0, 0.3 }, 0.3), position = Vec2.{ 0, 1 } };
// for 0..9 move_character(world, *hero, Vec2.{ 0, -0.1 }, 1.0 / 60);
// assert(hero.on_ground);
// ```
Character2D :: struct {
    // The shape's origin in the world. Capsules and boxes are typical.
    position: Vec2;
    shape: Shape2D;

    // Layers the character collides with.
    mask: u32 = 0xffffffff;

    // A body the character ignores, usually its own.
    ignore: Body2D_Id;

    // The direction that counts as up.
    up: Vec2 = .{ 0, 1 };

    // Steepest slope that counts as ground, in radians from flat.
    max_slope: float = 0.8;

    // A small gap kept between the character and what it touches, so it never gets stuck.
    skin: float = 0.01;

    // How far down the character looks for ground to stay glued to when it was grounded.
    snap_distance: float = 0.15;

    // Results of the last move.
    on_ground: bool;
    ground_normal: Vec2 = .{ 0, 1 };
    ground_body: Body2D_Id;
    hit_wall: bool;
    hit_ceiling: bool;

    // Seconds since the character was last on the ground (zero while grounded) and since it
    // landed, for coyote time and landing effects. Updated when `dt` is given.
    air_time: float;
    ground_time: float;
}

// Moves the character by `delta` (plus sticking to ground) and slides along what is in the way.
// Apply gravity yourself by including it in `delta`. Pass `dt` to keep `air_time` and
// `ground_time` current.
move_character :: (w: *World2D, ch: *Character2D, delta: Vec2, dt: float = 0) {
    poly := poly_of(*ch.shape);
    extent: float;

    for 0..poly.count - 1 extent = max(extent, length(poly.v[it]));

    extent += poly.radius;

    was_ground := ch.on_ground;

    ch.hit_wall = false;
    ch.hit_ceiling = false;

    min_ground_normal := dcos(ch.max_slope);
    pos := ch.position;
    remaining := delta;

    for 0..3 {
        len := length(remaining);
        if len < 0.000001 break;

        hit := character_cast(w, ch, *poly, extent, pos, remaining);
        if !hit.hit {
            pos = pos + remaining;
            break;
        }

        dir := remaining * (1 / len);
        advance := hit.fraction * len;

        pos = pos + dir * advance;
        left := remaining - dir * advance;
        n := hit.normal;
        up_n := dot(n, ch.up);

        if up_n >= min_ground_normal && dot(left, ch.up) <= 0 {
            // Walkable ground: follow the slope, keeping the horizontal travel.
            horizontal := left - ch.up * dot(left, ch.up);
            hlen := length(horizontal);

            if hlen < 0.000001 break;

            h_dir := horizontal * (1 / hlen);
            tangent := perp_left(n);

            if dot(tangent, h_dir) < 0 tangent = -tangent;

            along := dot(tangent, h_dir);
            if along < 0.1 break;

            remaining = tangent * (hlen / along);
        } else {
            if up_n < -0.7 ch.hit_ceiling = true;
            else if up_n < min_ground_normal ch.hit_wall = true;

            remaining = left - n * dot(left, n);
        }
    }

    // Look for ground underneath, and stay glued to it when walking downhill.
    ch.on_ground = false;
    ch.ground_body = .{};
    if dot(delta, ch.up) <= 0 {
        reach := ch.skin * 2 + ifx was_ground then ch.snap_distance else 0;
        probe := character_cast(w, ch, *poly, extent, pos, -ch.up * reach);

        if probe.hit && dot(probe.normal, ch.up) >= min_ground_normal {
            ch.on_ground = true;
            ch.ground_normal = probe.normal;
            ch.ground_body = probe.body;
            pos = pos - ch.up * (probe.fraction * reach);
        }
    }

    if !ch.on_ground ch.ground_normal = ch.up;

    ch.position = pos;

    if dt > 0 {
        if ch.on_ground {
            ch.air_time = 0;
            ch.ground_time += dt;
        } else {
            ch.air_time += dt;
            ch.ground_time = 0;
        }
    }
}

#scope_module

// Sweeps the character's shape along `translation` against everything it should collide with:
// sensors and the ignored body are skipped, one-sided chains only count from their open side, and
// one-way platforms only stop a character coming down onto them from above.
character_cast :: (
    w: *World2D,
    ch: *Character2D,
    poly: *Poly2D,
    extent: float,
    position: Vec2,
    translation: Vec2
) -> Cast_Hit2D {
    best: Cast_Hit2D;
    best.fraction = 1;

    q := Rot2.{};
    xf0 := Xf2D.{ position, q };
    xf1 := Xf2D.{ position + translation, q };
    box := merge(poly_aabb(poly, xf0), poly_aabb(poly, xf1));
    box = inflate(box, ch.skin);

    query_tree(w, box);
    best_proxy: s32 = -1;
    ignored := dense_of(w, ch.ignore);

    for proxy: w.query_buf {
        j := w.slot_dense[w.proxies[proxy].slot];
        if j == ignored continue;

        sj := *w.shape[j];
        if sj.sensor || (sj.layer & ch.mask) == 0 continue;

        other := shape_child_poly(w, xx j, w.proxies[proxy].child);
        xj := body_xf(w, xx j);

        if sj.one_sided && !on_open_side(*other, xj, position) continue;

        r := sweep_against(poly, xf0, xf1, extent, *other, xj, ch.skin);

        if sj.one_way {
            platform_up := rot_apply(xj.q, .{ 0, 1 });
            if r.initial_gap < 0 || dot(translation, platform_up) >= 0 continue;
        }

        if r.fraction < best.fraction || (r.fraction == best.fraction && best.hit && proxy < best_proxy) {
            n := unit2(r.point_a - r.point_b);
            if n.x == 0 && n.y == 0 n = -unit2(translation);
            if sj.one_way && dot(n, rot_apply(xj.q, .{ 0, 1 })) < 0.5 continue;

            best.hit = true;
            best.fraction = r.fraction;
            best.body = slot_id(w, w.body_slot[j]);
            best.point = r.point_b;
            best.normal = n;
            best_proxy = proxy;
        }
    }

    return best;
}
