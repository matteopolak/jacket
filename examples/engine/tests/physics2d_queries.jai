// Tests for 2D physics geometry: ray casts against analytic answers, shape casts, overlap and
// distance queries, the convex hull and the broadphase.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Testing";
P2Q :: #import,dir "../modules/Physics2D";
#import,dir "../modules/Engine_Math";

// The fraction along `o + t * d` at which it crosses segment `a`-`b`, or -1.
p2q_segment_hit :: (o: Vec2, d: Vec2, a: Vec2, b: Vec2) -> float {
    e := b - a;
    denom := d.x * e.y - d.y * e.x;

    if abs(denom) < 0.0000001 return -1;

    r := a - o;
    t := (r.x * e.y - r.y * e.x) / denom;
    u := (r.x * d.y - r.y * d.x) / denom;

    if t < 0 || t > 1 || u < 0 || u > 1 return -1;

    return t;
}

// The fraction at which the ray enters circle (`c`, `r`), or -1 (a start inside gives 0).
p2q_circle_hit :: (o: Vec2, d: Vec2, c: Vec2, r: float) -> float {
    s := o - c;
    a := dot(d, d);
    b := dot(s, d);
    k := dot(s, s) - r * r;

    if k <= 0 return 0;

    disc := b * b - a * k;
    if disc < 0 return -1;

    t := (-b - sqrt(disc)) / a;
    if t < 0 || t > 1 return -1;

    return t;
}

// Smallest non-negative hit fraction in a list that uses -1 for a miss, or -1.
p2q_first :: (a: float, b: float, c: float, d: float) -> float {
    best: float = -1;

    for v: float.[a, b, c, d] {
        if v >= 0 && (best < 0 || v < best) best = v;
    }

    return best;
}

// Rays from random positions towards a random target, for a shape at the origin turned by `angle`.
p2q_check_rays :: (t: *Test, shape: P2Q.Shape2D, angle: float, expected: (o: Vec2, d: Vec2) -> float, seed: u64) {
    w := P2Q.create_world();

    defer P2Q.close_world(w);
    body := P2Q.add_body(w, .{ kind = .STATIC, angle = angle }, shape);
    rng := Prng.{ state = seed };

    hits := 0;
    misses := 0;

    for 0..299 {
        o := Vec2.{ next_range(*rng, -4, 4), next_range(*rng, -4, 4) };
        target := Vec2.{ next_range(*rng, -2, 2), next_range(*rng, -2, 2) };
        d := target - o;

        // Skip rays that start inside the shape; those are tested separately.
        want := expected(o, d);

        if want == 0 continue;

        hit := P2Q.raycast(w, o, d);

        if want < 0 {
            expect(!hit.hit, "predicted a miss");
            misses += 1;
        } else {
            expect(hit.hit, "predicted a hit");

            if hit.hit {
                expect(abs(hit.fraction - want) < 0.0001, "fraction matches the analytic answer");
                expect(hit.body == body);
                expect(length(hit.point - (o + d * want)) < 0.001, "hit point");
                expect(dot(hit.normal, d) < 0, "normal faces the ray");
                expect(abs(length(hit.normal) - 1) < 0.001, "normal is unit length");
            }

            hits += 1;
        }
    }

    expect(hits > 20 && misses > 20, "the rays covered both hits and misses");
}

p2q_circle_expected :: (o: Vec2, d: Vec2) -> float {
    return p2q_circle_hit(o, d, .{ 0.5, 0 }, 1.5);
}

physics2d_raycast_circle_matches_analytic :: (t: *Test) {
    // The circle is centered on the body's origin.
    w := P2Q.create_world();

    defer P2Q.close_world(w);
    P2Q.add_body(w, .{ kind = .STATIC, position = .{ 0.5, 0 } }, P2Q.circle_shape(1.5));
    rng := Prng.{ state = 5 };

    for 0..299 {
        o := Vec2.{ next_range(*rng, -5, 5), next_range(*rng, -5, 5) };
        d := Vec2.{ next_range(*rng, -4, 4) - o.x, next_range(*rng, -4, 4) - o.y };
        want := p2q_circle_expected(o, d);

        if want == 0 continue;

        hit := P2Q.raycast(w, o, d);

        expect_equal(hit.hit, want >= 0);

        if hit.hit {
            expect(abs(hit.fraction - want) < 0.0001);
            expect(length(hit.normal - normalize(hit.point - Vec2.{ 0.5, 0 })) < 0.001);
        }
    }

    // A ray that starts inside hits at fraction 0.
    inside := P2Q.raycast(w, .{ 0.5, 0.2 }, .{ 3, 0 });

    expect(inside.hit && inside.fraction == 0);
} @test

p2q_box_edges :: (angle: float) -> [4] Vec2 {
    q := P2Q.rot2(angle);
    return .[P2Q.rot_apply(q, .{ -1, -0.5 }), P2Q.rot_apply(q, .{ 1, -0.5 }), P2Q.rot_apply(q, .{ 1, 0.5 }), P2Q.rot_apply(q, .{ -1, 0.5 })];
}

physics2d_raycast_box_matches_analytic :: (t: *Test) {
    angle: float = 0.6;
    w := P2Q.create_world();

    defer P2Q.close_world(w);
    P2Q.add_body(w, .{ kind = .STATIC, angle = angle }, P2Q.box_shape(1, 0.5));
    v := p2q_box_edges(angle);
    rng := Prng.{ state = 11 };
    hits := 0;

    for 0..399 {
        o := Vec2.{ next_range(*rng, -4, 4), next_range(*rng, -4, 4) };
        d := Vec2.{ next_range(*rng, -3, 3) - o.x, next_range(*rng, -3, 3) - o.y };
        want := p2q_first(p2q_segment_hit(o, d, v[0], v[1]), p2q_segment_hit(o, d, v[1], v[2]), p2q_segment_hit(o, d, v[2], v[3]), p2q_segment_hit(o, d, v[3], v[0]));

        // Starting inside the box shows up as a single crossing with the ray leaving; skip those.
        c := P2Q.rot_apply_inv(P2Q.rot2(angle), o);

        if abs(c.x) < 1.001 && abs(c.y) < 0.501 continue;

        hit := P2Q.raycast(w, o, d);

        expect_equal(hit.hit, want >= 0);

        if hit.hit {
            expect(abs(hit.fraction - want) < 0.0001, "box fraction");
            hits += 1;
        }
    }

    expect(hits > 20);
} @test

physics2d_raycast_polygon_capsule_and_edge :: (t: *Test) {
    // Polygon: a triangle from three points (the hull sorts them out).
    {
        w := P2Q.create_world();

        defer P2Q.close_world(w);
        tri := Vec2.[.{ -1, -1 }, .{ 2, -1 }, .{ 0, 2 }];

        P2Q.add_body(w, .{ kind = .STATIC }, P2Q.polygon_shape(tri));
        rng := Prng.{ state = 21 };
        hits := 0;

        for 0..299 {
            o := Vec2.{ next_range(*rng, -5, 5), next_range(*rng, -5, 5) };
            d := Vec2.{ next_range(*rng, -3, 3) - o.x, next_range(*rng, -3, 3) - o.y };
            want := p2q_first(p2q_segment_hit(o, d, tri[0], tri[1]), p2q_segment_hit(o, d, tri[1], tri[2]), p2q_segment_hit(o, d, tri[2], tri[0]), -1);

            // The body origin of a polygon is not its centroid, but positions are in the body's
            // frame and the body sits at the origin with no rotation, so world == local.
            p := o;
            inside := true;

            for i: 0..2 {
                e := tri[(i + 1) % 3] - tri[i];
                if (e.x * (p.y - tri[i].y) - e.y * (p.x - tri[i].x)) < 0 inside = false;
            }

            if inside continue;

            hit := P2Q.raycast(w, o, d);

            expect_equal(hit.hit, want >= 0);

            if hit.hit {
                expect(abs(hit.fraction - want) < 0.0001, "triangle fraction");
                hits += 1;
            }
        }

        expect(hits > 20);
    }

    // Capsule: segment (-1,0)-(1,0), radius 0.5. Analytic answer: two caps and two flat sides.
    {
        w := P2Q.create_world();

        defer P2Q.close_world(w);
        P2Q.add_body(w, .{ kind = .STATIC }, P2Q.capsule_shape(.{ -1, 0 }, .{ 1, 0 }, 0.5));
        rng := Prng.{ state = 31 };
        hits := 0;

        for 0..299 {
            o := Vec2.{ next_range(*rng, -5, 5), next_range(*rng, -5, 5) };
            d := Vec2.{ next_range(*rng, -3, 3) - o.x, next_range(*rng, -3, 3) - o.y };

            if abs(o.x) < 1.5 && abs(o.y) < 0.6 continue;

            top := p2q_segment_hit(o, d, .{ -1, 0.5 }, .{ 1, 0.5 });
            bottom := p2q_segment_hit(o, d, .{ -1, -0.5 }, .{ 1, -0.5 });
            left := p2q_circle_hit(o, d, .{ -1, 0 }, 0.5);
            right := p2q_circle_hit(o, d, .{ 1, 0 }, 0.5);
            want := p2q_first(top, bottom, left, right);

            hit := P2Q.raycast(w, o, d);

            expect_equal(hit.hit, want >= 0);

            if hit.hit {
                expect(abs(hit.fraction - want) < 0.0001, "capsule fraction");
                hits += 1;
            }
        }

        expect(hits > 20);
    }

    // Edge: a two-sided segment, hit from either side with the normal facing the ray.
    {
        w := P2Q.create_world();

        defer P2Q.close_world(w);
        P2Q.add_body(w, .{ kind = .STATIC }, P2Q.segment_shape(.{ -2, 1 }, .{ 2, 1 }));
        from_below := P2Q.raycast(w, .{ 0, 0 }, .{ 0, 3 });
        from_above := P2Q.raycast(w, .{ 0, 3 }, .{ 0, -3 });

        expect(from_below.hit && abs(from_below.fraction - 1.0 / 3) < 0.0001 && from_below.normal.y < 0);
        expect(from_above.hit && abs(from_above.fraction - 2.0 / 3) < 0.0001 && from_above.normal.y > 0);
        expect(!P2Q.raycast(w, .{ 3, 0 }, .{ 0, 3 }).hit, "misses past the end");
    }

    // Chain: a ray crosses several segments and finds the nearest.
    {
        w := P2Q.create_world();

        defer P2Q.close_world(w);
        pts := Vec2.[.{ -4, 0 }, .{ -2, 1 }, .{ 0, 0 }, .{ 2, 1 }, .{ 4, 0 }];

        P2Q.add_body(w, .{ kind = .STATIC }, P2Q.chain_shape(pts));
        hit := P2Q.raycast(w, .{ 1, 5 }, .{ 0, -10 });

        // The segment from (0,0) to (2,1) at x = 1 is at y = 0.5.
        expect(hit.hit && abs(hit.fraction - 0.45) < 0.0001);
        expect(abs(hit.normal.y) > 0.8);
    }

    // One-sided chain: collidable from the left (above, for left-to-right points) only.
    {
        w := P2Q.create_world();

        defer P2Q.close_world(w);
        pts := Vec2.[.{ -4, 0 }, .{ 4, 0 }];

        P2Q.add_body(w, .{ kind = .STATIC }, P2Q.chain_shape(pts, false, true));
        expect(P2Q.raycast(w, .{ 0, 2 }, .{ 0, -4 }).hit, "hit from above");
        expect(!P2Q.raycast(w, .{ 0, -2 }, .{ 0, 4 }).hit, "no hit from below");
    }
} @test

physics2d_raycast_all_and_filters :: (t: *Test) {
    w := P2Q.create_world();

    defer P2Q.close_world(w);
    a := P2Q.add_body(w, .{ kind = .STATIC, position = .{ 2, 0 } }, P2Q.circle_shape(0.5));
    b := P2Q.add_body(w, .{ kind = .STATIC, position = .{ 5, 0 } }, P2Q.circle_shape(0.5), .{ layer = 2 });
    c := P2Q.add_body(w, .{ kind = .STATIC, position = .{ 8, 0 } }, P2Q.circle_shape(0.5));

    P2Q.add_body(w, .{ kind = .STATIC, position = .{ 3.5, 0 } }, P2Q.circle_shape(0.2), .{ sensor = true });

    hits: [..] P2Q.Ray_Hit2D;

    defer array_free(hits);
    P2Q.raycast_all(w, .{ 0, 0 }, .{ 10, 0 }, *hits);
    expect_equal(hits.count, 3);
    expect(hits[0].body == a && hits[1].body == b && hits[2].body == c, "sorted nearest first, sensor skipped");
    expect(hits[0].fraction < hits[1].fraction && hits[1].fraction < hits[2].fraction);

    // The mask hides the layer-2 body.
    hits.count = 0;
    P2Q.raycast_all(w, .{ 0, 0 }, .{ 10, 0 }, *hits, 1);
    expect_equal(hits.count, 2);

    // Closest hit with a short ray stops at the first.
    expect(P2Q.raycast(w, .{ 0, 0 }, .{ 10, 0 }).body == a);
    expect(!P2Q.raycast(w, .{ 0, 0 }, .{ 1, 0 }).hit);
} @test

physics2d_shape_distance_and_casts :: (t: *Test) {
    // Distance between shapes against closed-form answers.
    d1 := P2Q.shape_distance(P2Q.circle_shape(1), .{ 0, 0 }, 0, P2Q.circle_shape(0.5), .{ 4, 0 }, 0);

    expect(abs(d1.distance - 2.5) < 0.0001, "circle to circle");

    d2 := P2Q.shape_distance(P2Q.box_shape(1, 1), .{ 0, 0 }, 0, P2Q.box_shape(1, 1), .{ 5, 0 }, 0);

    expect(abs(d2.distance - 3) < 0.0001, "box to box along an axis");
    expect(abs(d2.point_a.x - 1) < 0.0001 && abs(d2.point_b.x - 4) < 0.0001);

    d3 := P2Q.shape_distance(P2Q.box_shape(1, 1), .{ 0, 0 }, 0, P2Q.box_shape(1, 1), .{ 4, 4 }, 0);

    expect(abs(d3.distance - sqrt(8.0)) < 0.0001, "corner to corner");

    // A box turned 45 degrees: its tip reaches sqrt(2) along x.
    d4 := P2Q.shape_distance(P2Q.box_shape(1, 1), .{ 0, 0 }, PI / 4, P2Q.circle_shape(1), .{ 4, 0 }, 0);

    expect(abs(d4.distance - (4 - sqrt(2.0) - 1)) < 0.001, "rotated box to circle");

    d5 := P2Q.shape_distance(P2Q.capsule_shape(.{ 0, -1 }, .{ 0, 1 }, 0.5), .{ 0, 0 }, 0, P2Q.circle_shape(0.5), .{ 3, 2 }, 0);

    // The capsule's nearest core point is its top (0, 1); the circle center is at distance sqrt(9 + 1).
    expect(abs(d5.distance - (sqrt(10.0) - 1)) < 0.001, "capsule to circle");

    d6 := P2Q.shape_distance(P2Q.box_shape(1, 1), .{ 0, 0 }, 0, P2Q.box_shape(1, 1), .{ 1, 0.5 }, 0);

    expect(d6.distance == 0, "overlap is zero distance");

    // Shape cast: a circle moving at a wall.
    w := P2Q.create_world();

    defer P2Q.close_world(w);
    wall := P2Q.add_body(w, .{ kind = .STATIC, position = .{ 5, 0 } }, P2Q.box_shape(0.5, 5));
    hit := P2Q.shape_cast(w, P2Q.circle_shape(0.5), .{ 0, 0 }, 0, .{ 10, 0 });

    expect(hit.hit && hit.body == wall);
    expect(abs(hit.fraction - 0.4) < 0.002, "circle reaches the wall after 4 of 10 meters");
    expect(hit.normal.x < -0.99 && abs(hit.point.x - 4.5) < 0.001, "normal and point");

    // A box falling past the wall edge misses; a longer box touches it.
    expect(!P2Q.shape_cast(w, P2Q.box_shape(0.5, 0.5), .{ 0, 6 }, 0, .{ 10, 0 }).hit);
    expect(P2Q.shape_cast(w, P2Q.box_shape(0.5, 0.5), .{ 0, 5.4 }, 0, .{ 10, 0 }).hit);

    // Overlap and point queries.
    near := P2Q.add_body(w, .{ position = .{ -3, 0 } }, P2Q.circle_shape(1));
    found: [..] P2Q.Body2D_Id;

    defer array_free(found);
    P2Q.point_query(w, .{ -3.5, 0.2 }, *found);
    expect(found.count == 1 && found[0] == near);
    found.count = 0;
    P2Q.point_query(w, .{ -3, 1.2 }, *found);
    expect_equal(found.count, 0);
    P2Q.overlap_shape(w, P2Q.box_shape(1, 1), .{ -1.5, 0 }, 0, *found);
    expect_equal(found.count, 1);
    found.count = 0;
    P2Q.overlap_aabb(w, Aabb2.{ .{ -10, -10 }, .{ 10, 10 } }, *found);
    expect_equal(found.count, 2);
    found.count = 0;
    P2Q.overlap_aabb(w, Aabb2.{ .{ -10, -10 }, .{ 10, 10 } }, *found, 0);
    expect_equal(found.count, 0);
} @test

physics2d_hull_and_mass :: (t: *Test) {
    // Hull of scattered points drops interior and collinear points and winds counter-clockwise.
    pts := Vec2.[.{ 0, 0 }, .{ 2, 0 }, .{ 1, 0 }, .{ 1, 1 }, .{ 2, 2 }, .{ 0, 2 }, .{ 0.5, 0.5 }, .{ 0, 2.0005 }];
    s := P2Q.polygon_shape(pts);

    expect_equal(s.count, 4);
    area: float;

    for i: 0..s.count - 1 {
        j := (i + 1) % s.count;
        area += P2Q.det2(s.points[i], s.points[j]) * 0.5;
    }

    expect(abs(area - 4) < 0.0001, "counter-clockwise, area 4");

    // More than eight corners are reduced to eight.
    many: [24] Vec2;

    for 0..23 {
        s2, c2 := dsincos(cast(float) it * (TAU / 24));
        many[it] = .{ c2 * 3, s2 * 3 };
    }

    big := P2Q.polygon_shape(many);

    expect_equal(big.count, P2Q.MAX_POLY_VERTICES);

    // Masses: area times density.
    w := P2Q.create_world();

    defer P2Q.close_world(w);
    box := P2Q.add_body(w, .{}, P2Q.box_shape(1, 0.5), .{ density = 2 });

    expect(abs(P2Q.body_mass(w, box) - 4) < 0.0001);
    ball := P2Q.add_body(w, .{}, P2Q.circle_shape(1), .{ density = 1 });

    expect(abs(P2Q.body_mass(w, ball) - PI) < 0.0001);
    cap := P2Q.add_body(w, .{}, P2Q.capsule_shape(.{ 0, -1 }, .{ 0, 1 }, 0.5), .{ density = 1 });

    expect(abs(P2Q.body_mass(w, cap) - (2 * 1.0 + PI * 0.25)) < 0.0001);
    wall := P2Q.add_body(w, .{ kind = .STATIC }, P2Q.box_shape(1, 1));

    expect(P2Q.body_mass(w, wall) == 0);

    // A polygon not centered on its origin keeps its origin: the world tracks the center of mass.
    off := Vec2.[.{ 4, 4 }, .{ 6, 4 }, .{ 6, 6 }, .{ 4, 6 }];
    shifted := P2Q.add_body(w, .{ position = .{ 1, 1 } }, P2Q.polygon_shape(off));

    expect(length(P2Q.body_position(w, shifted) - Vec2.{ 1, 1 }) < 0.0001);
    expect(length(P2Q.body_center(w, shifted) - Vec2.{ 6, 6 }) < 0.0001);
    expect(length(P2Q.body_world_point(w, shifted, .{ 4, 4 }) - Vec2.{ 5, 5 }) < 0.0001);
} @test

physics2d_broadphase_pairs_match_brute_force :: (t: *Test) {
    w := P2Q.create_world();

    defer P2Q.close_world(w);
    rng := Prng.{ state = 4242 };

    P2Q.add_body(w, .{ kind = .STATIC, position = .{ 0, -1 } }, P2Q.box_shape(40, 1));
    P2Q.add_body(w, .{ kind = .STATIC }, P2Q.chain_shape(Vec2.[.{ -30, 0 }, .{ -10, 3 }, .{ 10, 1 }, .{ 30, 4 }]));

    for 0..139 {
        pos := Vec2.{ next_range(*rng, -30, 30), next_range(*rng, 0, 20) };
        shape := ifx it % 3 == 0 then P2Q.circle_shape(next_range(*rng, 0.2, 0.8)) else P2Q.box_shape(next_range(*rng, 0.2, 0.8), next_range(*rng, 0.2, 0.8));
        mat := P2Q.Material2D.{ layer = cast(u32) (1 << (it % 3)), mask = 0xffffffff, sensor = it % 17 == 0 };
        P2Q.add_body(w, .{ position = pos, kind = ifx it % 11 == 0 then P2Q.Body_Kind2D.KINEMATIC else .DYNAMIC }, shape, mat);
    }

    pairs: [..] u64;
    brute: [..] u64;

    defer {
        array_free(pairs);
        array_free(brute);
    }

    // Check at the start and again after the bodies have moved and some have gone to sleep.
    for round: 0..3 {
        P2Q.broadphase_pairs(w, *pairs);
        P2Q.broadphase_pairs_brute_force(w, *brute);
        expect_equal(pairs.count, brute.count);

        // Both are sorted ascending.
        // The brute-force list is in (p, q) order already; sort it for comparison.
        for i: 1..brute.count - 1 {
            key := brute[i];
            j := i - 1;

            while j >= 0 && brute[j] > key {
                brute[j + 1] = brute[j];
                j -= 1;
            }

            brute[j + 1] = key;
        }

        same := pairs.count == brute.count;

        for 0..pairs.count - 1 {
            if pairs[it] != brute[it] same = false;
        }

        expect(same, "tree pairs equal brute-force pairs");
        expect(pairs.count > 20, "the scene has pairs");

        for 0..59 P2Q.step(w);
    }

    n := w.proxies.count;

    expect(w.stats.pairs_tested < n * n / 2, "the tree found far fewer candidates than all pairs");
} @test
