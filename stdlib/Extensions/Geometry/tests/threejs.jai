// A translation of the math unit tests of three.js (MIT license, see three.js-LICENSE next to this
// file) for the shapes this module has: test/unit/src/math/{Ray,Box3,Sphere,Triangle,Plane,
// Frustum,Line3}.tests.js at commit 8c808ac855be78ef06f37f28f4ef5465254e03c9 of the mrdoob/three.js
// repository. Inputs are the same; each check asks the equivalent question of this module.
//
// Where the two libraries answer differently the translation keeps the input and asserts this
// module's documented answer:
//
// - A ray that starts inside a solid hits at distance 0 here, where three.js returns the point where
//   it leaves. The leaving point is checked with `ray_interval`.
// - three.js writes a plane as `dot(n, p) + constant = 0`; here it is `dot(n, p) = offset`, so
//   `offset = -constant`.
// - A 3D triangle holds no volume here: `contains` is checked as three.js defines it, through the
//   barycentric weights of the projection onto the triangle's plane.
// - three.js tests its mutable object API (`set`, `copy`, `clone`, `equals`, `applyMatrix4` on rays,
//   `expandBy*`, `setFrom*`, `getParameter`, `getBoundingSphere`, `Frustum.intersectsObject`) and a
//   ray-to-segment distance; this module has no such calls, so those tests are not translated.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
Threejs_Geometry :: #import "Extensions/Geometry";
#import "Math";

ZERO3 :: Vec3.ZERO;
ONE3 :: Vec3.ONE;
TWO3 :: Vec3.{ 2, 2, 2 };

// three.js `new Plane(normal, constant)`.
plane_of :: (normal: Vec3, constant: float32) -> Threejs_Geometry.Plane3 {
    return .{ normal, -constant };
}

// ---- Ray.tests.js ----

three_ray_at_and_look_at :: () {
    a := Ray3.{ origin = ONE3, direction = Vec3.{ 0, 0, 1 } };

    expect(point_at(a, 0) == ONE3 && point_at(a, -1) == Vec3.{ 1, 1, 0 } && point_at(a, 1) == Vec3.{ 1, 1, 2 }, "at");

    looking := ray_through(Ray3, TWO3, ONE3);

    expect(approx_equal(looking.direction, normalize(ONE3 - TWO3), 1.0e-6), "lookAt");
} @test

three_ray_closest_point_and_distance_to_point :: () {
    a := Ray3.{ origin = ONE3, direction = Vec3.{ 0, 0, 1 } };

    expect(closest_point(a, ZERO3) == ONE3, "behind the ray");
    expect(closest_point(a, Vec3.{ 0, 0, 50 }) == Vec3.{ 1, 1, 50 }, "in front of the ray");
    expect(closest_point(a, ONE3) == ONE3, "exactly on the ray");

    expect(approx_equal(distance_to(a, ZERO3), sqrt(3.0), 1.0e-6), "distance behind");
    expect(approx_equal(distance_to(a, Vec3.{ 0, 0, 50 }), sqrt(2.0), 1.0e-6), "distance in front");
    expect(distance_to(a, ONE3) == 0, "distance on the ray");
    expect(approx_equal(distance_squared_to(a, ZERO3), 3, 1.0e-6), "squared distance behind");
    expect(approx_equal(distance_squared_to(a, Vec3.{ 0, 0, 50 }), 2, 1.0e-6), "squared distance in front");
    expect(distance_squared_to(a, ONE3) == 0, "squared distance on the ray");
} @test

three_ray_intersect_sphere :: () {
    tolerance :: 1.0e-4;
    a0 := Ray3.{ origin = ZERO3, direction = Vec3.{ 0, 0, -1 } };
    a1 := Ray3.{ origin = ONE3, direction = Vec3.{ -1, 0, 0 } };

    _, ok := raycast(a0, Sphere3.{ Vec3.{ 0, 0, 3 }, 2 });

    expect(!ok, "sphere behind the ray");

    _, ok = raycast(a0, Sphere3.{ Vec3.{ 3, 0, -1 }, 2 });
    expect(!ok, "sphere in front but too far right");

    _, ok = raycast(a1, Sphere3.{ Vec3.{ 1, -2, 1 }, 2 });
    expect(!ok, "sphere below the ray");

    hit, found := raycast(a1, Sphere3.{ Vec3.{ -1, 1, 1 }, 1 });

    expect(found && approx_equal(hit.point, Vec3.{ 0, 1, 1 }, tolerance), "sphere left of a1");

    hit, found = raycast(a0, Sphere3.{ Vec3.{ 0, 0, -2 }, 1 });
    expect(found && approx_equal(hit.point, Vec3.{ 0, 0, -1 }, tolerance), "sphere in front of a0");

    hit, found = raycast(a0, Sphere3.{ Vec3.{ 2, 0, -1 }, 2 });
    expect(found && approx_equal(hit.point, Vec3.{ 0, 0, -1 }, tolerance), "grazing the left edge");

    _, ok = raycast(a0, Sphere3.{ Vec3.{ 2.01, 0, -1 }, 2 });
    expect(!ok, "a fraction farther right just misses");

    // The origin is inside: three.js returns the exit point, this module a hit at 0 and the exit
    // through ray_interval.
    inside := Sphere3.{ ZERO3, 1 };

    hit, found = raycast(a0, inside);
    _, exit, interval_ok := ray_interval(a0, inside);

    expect(found && hit.distance == 0 && interval_ok && approx_equal(point_at(a0, exit), Vec3.{ 0, 0, -1 }, tolerance), "surrounds the origin");

    _, exit, interval_ok = ray_interval(a0, Sphere3.{ Vec3.{ 0, 0, 1 }, 4 });
    expect(interval_ok && approx_equal(point_at(a0, exit), Vec3.{ 0, 0, -3 }, tolerance), "center behind the origin");

    _, exit, interval_ok = ray_interval(a0, Sphere3.{ Vec3.{ 0, 0, -1 }, 4 });
    expect(interval_ok && approx_equal(point_at(a0, exit), Vec3.{ 0, 0, -5 }, tolerance), "center in front of the origin");

    _, ok = raycast(a0, Sphere3.{ Vec3.{ 0, 0, -1 }, -1 });
    expect(!ok, "an empty sphere is never hit");
} @test

three_ray_intersects_sphere :: () {
    a := Ray3.{ origin = ONE3, direction = Vec3.{ 0, 0, 1 } };

    _, ok0 := raycast(a, Sphere3.{ ZERO3, 0.5 });
    _, ok1 := raycast(a, Sphere3.{ ZERO3, 1.5 });
    _, ok2 := raycast(a, Sphere3.{ ONE3, 0.1 });
    _, ok3 := raycast(a, Sphere3.{ TWO3, 0.1 });
    _, ok4 := raycast(a, Sphere3.{ TWO3, 1 });

    expect(!ok0 && !ok1 && ok2 && !ok3 && !ok4, tprint("% % % % %", ok0, ok1, ok2, ok3, ok4));
} @test

three_ray_intersect_plane :: () {
    a := Ray3.{ origin = ONE3, direction = Vec3.{ 0, 0, 1 } };

    // The plane z = -1 lies behind the origin.
    _, ok := raycast(a, from_point_normal(Threejs_Geometry.Plane3, Vec3.{ 1, 1, -1 }, Vec3.Z));

    expect(!ok, "plane behind");

    _, ok = raycast(a, from_point_normal(Threejs_Geometry.Plane3, Vec3.{ 1, 1, 0 }, Vec3.Z));
    expect(!ok, "plane behind, through the xy plane");

    // The origin is on the plane z = 1.
    hit, found := raycast(a, from_point_normal(Threejs_Geometry.Plane3, Vec3.{ 1, 1, 1 }, Vec3.Z));

    expect(found && hit.point == a.origin, "plane through the origin");

    // The ray lies in the plane x = 1.
    hit, found = raycast(a, from_point_normal(Threejs_Geometry.Plane3, ONE3, Vec3.X));
    expect(found && hit.point == a.origin, "ray inside the plane");

    _, ok = raycast(a, from_point_normal(Threejs_Geometry.Plane3, ZERO3, Vec3.X));
    expect(!ok, "parallel plane that does not hold the ray");

    // three.js `intersectsPlane` as a question of distance along the ray.
    for pair: (struct {
        point: Vec3;
        hit: bool;
    }).[.{ Vec3.{ 1, 1, 2 }, true }, .{ Vec3.{ 1, 1, 1 }, true }, .{ Vec3.{ 1, 1, 0 }, false }, .{ ONE3, true }] {
        _, reached := raycast(a, from_point_normal(Threejs_Geometry.Plane3, pair.point, Vec3.Z));
        expect(reached == pair.hit, tprint("plane through % reached %", pair.point, reached));
    }
} @test

three_ray_intersect_box :: () {
    tolerance :: 1.0e-4;
    box := Aabb3.{ Vec3.NEG_ONE, Vec3.ONE };

    a := Ray3.{ Vec3.{ -2, 0, 0 }, Vec3.X };
    hit, ok := raycast(a, box);

    expect(ok && approx_equal(hit.point, Vec3.{ -1, 0, 0 }, tolerance), "toward the box");

    b := Ray3.{ Vec3.{ -2, 0, 0 }, Vec3.NEG_X };

    _, ok = raycast(b, box);
    expect(!ok, "pointing away");

    // Inside the box: three.js gives the exit point.
    c := Ray3.{ ZERO3, Vec3.X };

    hit, ok = raycast(c, box);
    _, exit, interval_ok := ray_interval(c, box);

    expect(ok && hit.distance == 0 && interval_ok && approx_equal(point_at(c, exit), Vec3.X, tolerance), "inside");

    d := Ray3.{ Vec3.{ 0, 2, 1 }, normalize(Vec3.{ 0, -1, -1 }) };

    hit, ok = raycast(d, box);
    expect(ok && approx_equal(hit.point, Vec3.Y, tolerance), "tilted");

    // Along a side of the box, in front: the ray touches an edge, and touching counts.
    e := Ray3.{ Vec3.{ 1, -2, 1 }, Vec3.Y };

    hit, ok = raycast(e, box);
    expect(ok && approx_equal(hit.point, Vec3.{ 1, -1, 1 }, tolerance), "along a side, box in front");

    f := Ray3.{ Vec3.{ 1, -2, 0 }, Vec3.NEG_Y };

    _, ok = raycast(f, box);
    expect(!ok, "along a side, box behind");
} @test

three_ray_intersect_triangle :: () {
    epsilon :: 1.0e-5;
    ray := Ray3.{ origin = ZERO3, direction = ZERO3 };
    a := Vec3.{ 1, 1, 0 };
    b := Vec3.{ 0, 1, 1 };
    c := Vec3.{ 1, 0, 1 };

    _, ok := raycast(ray, Triangle3.{ a, b, c });

    expect(!ok, "no intersection if the direction is zero");

    ray.direction = ONE3;

    // The direction is not a unit vector, so distances count in its lengths: the hit is at 2/3.
    hit, found := raycast(ray, Triangle3.{ a, b, c });

    expect(found && approx_equal(hit.point, Vec3.{ 2.0 / 3, 2.0 / 3, 2.0 / 3 }, epsilon), "a hit from the back side too");
    expect(found && approx_equal(hit.distance, 2.0 / 3, epsilon), "in lengths of the direction");

    // Corners moved so that the ray passes outside each edge in turn.
    b = -b;
    _, ok = raycast(ray, Triangle3.{ a, b, c });
    expect(!ok, "outside the first edge");

    a = -a;
    _, ok = raycast(ray, Triangle3.{ a, b, c });
    expect(!ok, "outside the second edge");

    b = -b;
    _, ok = raycast(ray, Triangle3.{ a, b, c });
    expect(!ok, "outside the third edge");

    a = -a;
    b = -b;
    ray.direction = -ray.direction;
    _, ok = raycast(ray, Triangle3.{ a, b, c });
    expect(!ok, "looking in the wrong direction");
} @test

three_ray_hits_the_shared_edge_of_two_triangles :: () {
    // Two triangles forming a quad share the diagonal edge from (-2, -2, -2) to (2, -2, 2). A ray aimed
    // at the middle of that edge must hit one of them: no gap may let it through.
    first := Triangle3.{ Vec3.{ -2, -2, 2 }, Vec3.{ -2, -2, -2 }, Vec3.{ 2, -2, 2 } };
    second := Triangle3.{ Vec3.{ -2, -2, -2 }, Vec3.{ 2, -2, -2 }, Vec3.{ 2, -2, 2 } };
    seam := Vec3.{ 0, -2, 0 };
    origin := Vec3.{ -4, -9, 0.4 };
    ray := ray_through(Ray3, origin, seam);

    hit1, ok1 := raycast(ray, first);
    hit2, ok2 := raycast(ray, second);

    expect(ok1 || ok2, "the ray slipped through the seam");

    hit := ifx ok1 then hit1 else hit2;

    expect(distance(hit.point, seam) <= 1.0e-5, tprint("hit % is off the seam", hit.point));
} @test

// ---- Box3.tests.js ----

three_box_empty_and_measures :: () {
    expect(is_empty(Aabb3.{}), "a new box is empty");
    expect(!is_empty(Aabb3.{ ZERO3, ZERO3 }) && !is_empty(Aabb3.{ ZERO3, ONE3 }), "points and unit boxes are not empty");
    expect(is_empty(Aabb3.{ TWO3, ONE3 }), "max below min is empty");

    expect(center(Aabb3.{ ZERO3, ZERO3 }) == ZERO3 && center(Aabb3.{ ZERO3, ONE3 }) == ONE3 * 0.5, "getCenter");
    expect(size(Aabb3.{ ZERO3, ZERO3 }) == ZERO3 && size(Aabb3.{ ZERO3, ONE3 }) == ONE3, "getSize");
} @test

three_box_expand :: () {
    a := Aabb3.{ ZERO3, ZERO3 };

    a = merge(a, ZERO3);
    expect(size(a) == ZERO3, "expandByPoint zero");
    a = merge(a, ONE3);
    expect(size(a) == ONE3, "expandByPoint one");
    a = merge(a, -ONE3);
    expect(size(a) == ONE3 * 2 && center(a) == ZERO3, "expandByPoint minus one");

    b := Aabb3.{ ZERO3, ZERO3 };

    b = inflate(b, 0);
    expect(size(b) == ZERO3, "expandByScalar 0");
    b = inflate(b, 1);
    expect(size(b) == ONE3 * 2 && center(b) == ZERO3, "expandByScalar 1");
} @test

three_box_contains :: () {
    a := Aabb3.{ ZERO3, ZERO3 };

    expect(contains(a, ZERO3) && !contains(a, ONE3), "containsPoint of a point box");

    a = inflate(a, 1);
    expect(contains(a, ZERO3) && contains(a, ONE3) && contains(a, -ONE3), "containsPoint after expanding");

    p := Aabb3.{ ZERO3, ZERO3 };
    b := Aabb3.{ ZERO3, ONE3 };
    c := Aabb3.{ -ONE3, ONE3 };

    expect(contains(p, p) && !contains(p, b) && !contains(p, c), "containsBox, small outer");
    expect(contains(b, p) && contains(c, p) && !contains(b, c), "containsBox, large outer");
} @test

three_box_intersects_box :: () {
    a := Aabb3.{ ZERO3, ZERO3 };
    b := Aabb3.{ ZERO3, ONE3 };
    c := Aabb3.{ -ONE3, ONE3 };

    expect(overlaps(a, a) && overlaps(a, b) && overlaps(a, c) && overlaps(b, a) && overlaps(c, a) && overlaps(b, c), "touching and nested");

    moved := Aabb3.{ b.min + TWO3, b.max + TWO3 };

    expect(!overlaps(a, moved) && !overlaps(moved, a) && !overlaps(moved, c), "moved away");
} @test

three_box_intersects_sphere_plane_and_triangle :: () {
    a := Aabb3.{ ZERO3, ONE3 };

    expect(overlaps(a, Sphere3.{ ZERO3, 1 }), "sphere");
    expect(!overlaps(a, Sphere3.{ TWO3, 1 }), "far sphere");
    expect(!overlaps(a, Sphere3.{ ONE3 * 0.5, -1 }), "an empty sphere does not intersect");

    // Planes as dot(n, p) + constant = 0.
    diagonal := normalize(ONE3);

    expect(!overlaps(a, plane_of(Vec3.Y, 1)), "plane b");
    expect(!overlaps(a, plane_of(Vec3.Y, 1.25)), "plane c");
    expect(!overlaps(a, plane_of(Vec3.NEG_Y, 1.25)), "plane d");
    expect(!overlaps(a, plane_of(Vec3.Y, 0.25)), "plane e");
    expect(overlaps(a, plane_of(Vec3.Y, -0.25)), "plane f");
    expect(overlaps(a, plane_of(Vec3.Y, -0.75)), "plane g");
    expect(overlaps(a, plane_of(Vec3.Y, -1)), "plane h");
    expect(overlaps(a, plane_of(diagonal, -1.732)), "plane i");
    expect(!overlaps(a, plane_of(diagonal, -1.733)), "plane j");

    box := Aabb3.{ ONE3, TWO3 };
    b := Triangle3.{ Vec3.{ 1.5, 1.5, 2.5 }, Vec3.{ 2.5, 1.5, 1.5 }, Vec3.{ 1.5, 2.5, 1.5 } };
    t := Triangle3.{ Vec3.{ 1.5, 1.5, 3.5 }, Vec3.{ 3.5, 1.5, 1.5 }, Vec3.{ 1.5, 1.5, 1.5 } };
    d := Triangle3.{ Vec3.{ 1.5, 1.75, 3 }, Vec3.{ 3, 1.75, 1.5 }, Vec3.{ 1.5, 2.5, 1.5 } };
    e := Triangle3.{ Vec3.{ 1.5, 1.8, 3 }, Vec3.{ 3, 1.8, 1.5 }, Vec3.{ 1.5, 2.5, 1.5 } };
    f := Triangle3.{ Vec3.{ 1.5, 2.5, 3 }, Vec3.{ 3, 2.5, 1.5 }, Vec3.{ 1.5, 2.5, 1.5 } };

    expect(overlaps(box, b) && overlaps(box, t) && overlaps(box, d), "triangles that meet the box");
    expect(!overlaps(box, e) && !overlaps(box, f), "triangles that miss the box");
} @test

three_box_clamp_distance_and_combine :: () {
    a := Aabb3.{ ZERO3, ZERO3 };
    b := Aabb3.{ -ONE3, ONE3 };

    expect(closest_point(a, ZERO3) == ZERO3 && closest_point(a, ONE3) == ZERO3 && closest_point(a, -ONE3) == ZERO3, "clampPoint of a point box");
    expect(closest_point(b, TWO3) == ONE3 && closest_point(b, ONE3) == ONE3 && closest_point(b, ZERO3) == ZERO3, "clampPoint, positive side");
    expect(closest_point(b, -ONE3) == -ONE3 && closest_point(b, -TWO3) == -ONE3, "clampPoint, negative side");

    root3 := sqrt(3.0);

    expect(distance_to(a, ZERO3) == 0 && approx_equal(distance_to(a, ONE3), root3, 1.0e-6) && approx_equal(distance_to(a, -ONE3), root3, 1.0e-6), "distanceToPoint of a point box");
    expect(approx_equal(distance_to(b, TWO3), root3, 1.0e-6) && distance_to(b, ONE3) == 0 && distance_to(b, ZERO3) == 0 && distance_to(b, -ONE3) == 0, "distanceToPoint inside");
    expect(approx_equal(distance_to(b, -TWO3), root3, 1.0e-6), "distanceToPoint, negative side");

    c := Aabb3.{ ZERO3, ONE3 };

    expect(intersection(a, a) == a && intersection(a, c) == a && intersection(c, c) == c && intersection(a, b) == a && intersection(c, b) == c && intersection(b, b) == b, "intersect");
    expect(merge(a, a) == a && merge(a, c) == c && merge(a, b) == b && merge(c, b) == b, "union");

    moved := Vec3.{ 1, -2, 1 };
    moved_by := translation(Mat4, moved);

    for box: Aabb3.[a, c, b, Aabb3.{ -ONE3, ZERO3 }] {
        shifted := transform(box, moved_by);

        expect(approx_equal(shifted.min, box.min + moved, 1.0e-6) && approx_equal(shifted.max, box.max + moved, 1.0e-6), "applyMatrix4 of a translation");
    }
} @test

// ---- Sphere.tests.js ----

three_sphere_contains_distance_and_intersects :: () {
    a := Sphere3.{ ONE3, 1 };

    expect(!contains(a, ZERO3) && contains(a, ONE3), "containsPoint");

    point := Sphere3.{ ZERO3, 0 };

    expect(contains(point, point.center), "a radius 0 sphere holds its center");

    empty := Sphere3.{ ZERO3, -1 };

    expect(!contains(empty, empty.center) && !contains(empty, Vec3.{ 0.5, 0, 0 }), "an empty sphere contains no points");

    expect(approx_equal(distance_to(a, ZERO3), 0.7320, 0.001) && distance_to(a, ONE3) == 0, "distanceToPoint, zero inside");

    b := Sphere3.{ ZERO3, 1 };
    c := Sphere3.{ ZERO3, 0.25 };

    expect(overlaps(a, b) && !overlaps(a, c), "intersectsSphere");

    big := Sphere3.{ ZERO3, 3 };
    gone := Sphere3.{ Vec3.X, -1 };

    expect(!overlaps(big, gone) && !overlaps(gone, big), "an empty sphere intersects nothing");

    unit := Sphere3.{ ZERO3, 1 };

    expect(overlaps(unit, Aabb3.{ ZERO3, ONE3 }) && !overlaps(Sphere3.{ Vec3.{ -5, -5, -5 }, 1 }, Aabb3.{ ZERO3, ONE3 }), "intersectsBox");

    expect(overlaps(unit, plane_of(Vec3.Y, 1)) && !overlaps(unit, plane_of(Vec3.Y, 1.25)) && !overlaps(unit, plane_of(Vec3.NEG_Y, 1.25)), "intersectsPlane");

    expect(closest_point(a, Vec3.{ 1, 1, 3 }) == Vec3.{ 1, 1, 2 } && closest_point(a, Vec3.{ 1, 1, -3 }) == Vec3.{ 1, 1, 0 }, "clampPoint");
} @test

three_sphere_bounds_and_transform :: () {
    a := Sphere3.{ ONE3, 1 };

    expect(bounds(a) == Aabb3.{ ZERO3, TWO3 }, "getBoundingBox");
    expect(bounds(Sphere3.{ ZERO3, 0 }) == Aabb3.{ ZERO3, ZERO3 }, "a point sphere");
    expect(is_empty(bounds(Sphere3.{ ZERO3, -1 })), "an empty sphere has an empty box");

    moved := translation(Mat4, Vec3.{ 1, -2, 1 });
    box := bounds(transform(a, moved));
    want := transform(bounds(a), moved);

    expect(approx_equal(box.min, want.min, 1.0e-6) && approx_equal(box.max, want.max, 1.0e-6), "applyMatrix4");
} @test

// ---- Triangle.tests.js ----

three_triangle_area_normal_and_plane :: () {
    flat := Triangle3.{};
    right := Triangle3.{ ZERO3, Vec3.X, Vec3.Y };
    side := Triangle3.{ Vec3.{ 2, 0, 0 }, ZERO3, Vec3.{ 0, 0, 2 } };
    line := Triangle3.{ Vec3.{ 2, 0, 0 }, ZERO3, Vec3.{ 3, 0, 0 } };

    expect(area(flat) == 0 && area(right) == 0.5 && area(side) == 2 && area(line) == 0, "getArea");
    expect(normal(flat) == ZERO3 && normal(right) == Vec3.Z && normal(side) == Vec3.Y, "getNormal");

    for t: Triangle3.[right, side] {
        p := plane_through(Threejs_Geometry.Plane3, t.a, t.b, t.c);

        expect(signed_distance(p, t.a) == 0 && signed_distance(p, t.b) == 0 && signed_distance(p, t.c) == 0, "getPlane holds the corners");
        expect(p.normal == normal(t), "getPlane faces the normal");
    }

    degenerate := plane_through(Threejs_Geometry.Plane3, flat.a, flat.b, flat.c);

    expect(degenerate.normal == ZERO3 && degenerate.offset == 0, "getPlane of a degenerate triangle has no NaN");
} @test

three_triangle_barycentric_and_contains :: () {
    flat := Triangle3.{};

    for p: Vec3.[flat.a, flat.b, flat.c] {
        _, ok := barycentric(flat, p);
        expect(!ok, "a degenerate triangle has no weights");
    }

    for t: Triangle3.[.{ ZERO3, Vec3.X, Vec3.Y }, .{ Vec3.{ 2, 0, 0 }, ZERO3, Vec3.{ 0, 0, 2 } }] {
        midpoint := (t.a + t.b + t.c) / 3;
        w, ok := barycentric(t, t.a);

        expect(ok && w == Vec3.X, "weights at a");
        w, ok = barycentric(t, t.b);
        expect(ok && w == Vec3.Y, "weights at b");
        w, ok = barycentric(t, t.c);
        expect(ok && w == Vec3.Z, "weights at c");
        w, ok = barycentric(t, midpoint);
        expect(ok && approx_equal(w, Vec3.{ 1.0 / 3, 1.0 / 3, 1.0 / 3 }, 1.0e-4), "weights at the midpoint");

        // three.js containsPoint: every weight at least 0.
        for p: Vec3.[t.a, t.b, t.c, midpoint] {
            w, ok = barycentric(t, p);
            expect(ok && w.x >= 0 && w.y >= 0 && w.z >= 0, "contained");
        }

        w, ok = barycentric(t, -ONE3);
        expect(ok && (w.x < 0 || w.y < 0 || w.z < 0), "a point off the triangle");
    }
} @test

three_triangle_intersects_box_and_closest_point :: () {
    a := Aabb3.{ ONE3, TWO3 };
    b := Triangle3.{ Vec3.{ 1.5, 1.5, 2.5 }, Vec3.{ 2.5, 1.5, 1.5 }, Vec3.{ 1.5, 2.5, 1.5 } };
    c := Triangle3.{ Vec3.{ 1.5, 1.5, 3.5 }, Vec3.{ 3.5, 1.5, 1.5 }, Vec3.{ 1.5, 1.5, 1.5 } };
    d := Triangle3.{ Vec3.{ 1.5, 1.75, 3 }, Vec3.{ 3, 1.75, 1.5 }, Vec3.{ 1.5, 2.5, 1.5 } };
    e := Triangle3.{ Vec3.{ 1.5, 1.8, 3 }, Vec3.{ 3, 1.8, 1.5 }, Vec3.{ 1.5, 2.5, 1.5 } };
    f := Triangle3.{ Vec3.{ 1.5, 2.5, 3 }, Vec3.{ 3, 2.5, 1.5 }, Vec3.{ 1.5, 2.5, 1.5 } };

    expect(overlaps(b, a) && overlaps(c, a) && overlaps(d, a) && !overlaps(e, a) && !overlaps(f, a), "intersectsBox");

    t := Triangle3.{ Vec3.{ -1, 0, 0 }, Vec3.X, Vec3.Y };

    expect(closest_point(t, Vec3.{ 0, 0.5, 0 }) == Vec3.{ 0, 0.5, 0 }, "inside");
    expect(closest_point(t, t.a) == t.a && closest_point(t, t.b) == t.b && closest_point(t, t.c) == t.c, "on a corner");
    expect(closest_point(t, ZERO3) == ZERO3, "on an edge");
    expect(closest_point(t, Vec3.{ -2, 0, 0 }) == Vec3.{ -1, 0, 0 }, "outside past a");
    expect(closest_point(t, Vec3.{ 2, 0, 0 }) == Vec3.X, "outside past b");
    expect(closest_point(t, Vec3.{ 0, 2, 0 }) == Vec3.Y, "outside past c");
    expect(closest_point(t, Vec3.{ 0, -2, 0 }) == ZERO3, "outside past the base");

    pinched := Triangle3.{ ZERO3, ZERO3, Vec3.{ 2, 0, 0 } };

    expect(closest_point(pinched, Vec3.{ 1, 1, 0 }) == Vec3.X, "a degenerate triangle where a and b coincide");

    // isFrontFacing: the normal opposes the direction the triangle is seen along.
    facing := Triangle3.{ ZERO3, Vec3.X, Vec3.Y };
    turned := Triangle3.{ ZERO3, Vec3.Y, Vec3.X };

    expect(dot(normal(facing), Vec3.NEG_Z) < 0 && dot(normal(turned), Vec3.NEG_Z) >= 0 && dot(normal(Triangle3.{}), Vec3.NEG_Z) >= 0, "isFrontFacing");
} @test

// ---- Plane.tests.js ----

three_plane_distance_negate_and_project :: () {
    // Plane((2, 0, 0), -2) normalized is x = 1.
    a := from_point_normal(Threejs_Geometry.Plane3, Vec3.X, Vec3.{ 2, 0, 0 });

    expect(signed_distance(a, Vec3.{ 4, 0, 0 }) == 3 && signed_distance(a, Vec3.X) == 0, "distanceToPoint");

    negated := flip(a);

    expect(signed_distance(negated, Vec3.{ 4, 0, 0 }) == -3 && signed_distance(negated, Vec3.X) == 0, "negate");

    projected := closest_point(a, ZERO3);

    expect(signed_distance(a, projected) == 0 && projected == Vec3.X, "projectPoint");

    x := plane_of(Vec3.X, 0);

    expect(closest_point(x, Vec3.{ 10, 0, 0 }) == ZERO3 && closest_point(x, Vec3.{ -10, 0, 0 }) == ZERO3, "projectPoint onto x = 0");

    y := plane_of(Vec3.Y, -1);

    expect(closest_point(y, ZERO3) == Vec3.Y && closest_point(y, Vec3.Y) == Vec3.Y, "projectPoint onto y = 1");

    // distanceToSphere: the signed distance of the center, less the radius.
    sphere := Sphere3.{ Vec3.{ 2, 0, 0 }, 1 };

    expect(signed_distance(plane_of(Vec3.X, 0), sphere.center) - sphere.radius == 1, "distanceToSphere in front");
    expect(signed_distance(plane_of(Vec3.X, 2), sphere.center) - sphere.radius == 3, "distanceToSphere");
    expect(signed_distance(plane_of(Vec3.X, -2), sphere.center) - sphere.radius == -1, "distanceToSphere behind");
} @test

three_plane_intersects_line_box_and_sphere :: () {
    line := Segment3.{ Vec3.{ -10, 0, 0 }, Vec3.{ 10, 0, 0 } };

    expect(overlaps(line, plane_of(Vec3.X, 0)), "the plane x = 0 crosses the line");
    expect(overlaps(line, plane_of(Vec3.X, -3)), "the plane x = 3 crosses the line");
    expect(!overlaps(line, plane_of(Vec3.X, -20)), "the plane x = 20 lies outside the segment");

    box := Aabb3.{ ZERO3, ONE3 };

    expect(!overlaps(plane_of(Vec3.Y, 1), box) && !overlaps(plane_of(Vec3.Y, 1.25), box) && !overlaps(plane_of(Vec3.NEG_Y, 1.25), box) && !overlaps(plane_of(Vec3.Y, 0.25), box), "planes past the box");
    expect(overlaps(plane_of(Vec3.Y, -0.25), box) && overlaps(plane_of(Vec3.Y, -0.75), box) && overlaps(plane_of(Vec3.Y, -1), box), "planes through the box");

    sphere := Sphere3.{ ZERO3, 1 };

    expect(overlaps(plane_of(Vec3.Y, 1), sphere) && !overlaps(plane_of(Vec3.Y, 1.25), sphere) && !overlaps(plane_of(Vec3.NEG_Y, 1.25), sphere), "sphere");
} @test

// ---- Frustum.tests.js ----

// three.js `makePerspective(left, right, top, bottom, near, far)`, depth -1 to 1.
perspective_from_edges :: (left: float64, right: float64, top: float64, bottom: float64, near: float64, far: float64) -> DMat4 {
    return from_rows(
        DVec4.{ 2 * near / (right - left), 0, (right + left) / (right - left), 0 },
        DVec4.{ 0, 2 * near / (top - bottom), (top + bottom) / (top - bottom), 0 },
        DVec4.{ 0, 0, -(far + near) / (far - near), -2 * far * near / (far - near) },
        DVec4.{ 0, 0, -1, 0 }
    );
}

three_frustum_from_an_orthographic_matrix :: () {
    // makeOrthographic(-1, 1, 1, -1, 1, 100)
    a := frustum_no(DFrustum, orthographic_rh_no(DMat4, -1, 1, -1, 1, 1, 100));

    expect(!contains(a, DVec3.{ 0, 0, 0 }), "origin");
    expect(contains(a, DVec3.{ 0, 0, -50 }) && contains(a, DVec3.{ 0, 0, -1.001 }), "on the axis");
    expect(contains(a, DVec3.{ -1, -1, -1.001 }) && !contains(a, DVec3.{ -1.1, -1.1, -1.001 }), "left bottom, near");
    expect(contains(a, DVec3.{ 1, 1, -1.001 }) && !contains(a, DVec3.{ 1.1, 1.1, -1.001 }), "right top, near");
    expect(contains(a, DVec3.{ 0, 0, -99.999 }) && contains(a, DVec3.{ -0.999, -0.999, -99.999 }), "far, inside");
    expect(!contains(a, DVec3.{ -1.1, -1.1, -100.1 }) && contains(a, DVec3.{ 0.999, 0.999, -99.999 }), "far, left bottom");
    expect(!contains(a, DVec3.{ 1.1, 1.1, -100.1 }) && !contains(a, DVec3.{ 0, 0, -101 }), "far, outside");
} @test

three_frustum_from_a_perspective_matrix :: () {
    a := frustum_no(DFrustum, perspective_from_edges(-1, 1, 1, -1, 1, 100));

    expect(!contains(a, DVec3.{ 0, 0, 0 }), "origin");
    expect(contains(a, DVec3.{ 0, 0, -50 }) && contains(a, DVec3.{ 0, 0, -1.001 }), "on the axis");
    expect(contains(a, DVec3.{ -1, -1, -1.001 }) && !contains(a, DVec3.{ -1.1, -1.1, -1.001 }), "left bottom, near");
    expect(contains(a, DVec3.{ 1, 1, -1.001 }) && !contains(a, DVec3.{ 1.1, 1.1, -1.001 }), "right top, near");
    expect(contains(a, DVec3.{ 0, 0, -99.999 }) && contains(a, DVec3.{ -99.999, -99.999, -99.999 }), "far, inside");
    expect(!contains(a, DVec3.{ -100.1, -100.1, -100.1 }), "far, left bottom, outside");
    expect(contains(a, DVec3.{ 99.999, 99.999, -99.999 }) && !contains(a, DVec3.{ 100.1, 100.1, -100.1 }), "far, right top");
    expect(!contains(a, DVec3.{ 0, 0, -101 }), "past the far plane");
} @test

three_frustum_intersects_sphere :: () {
    a := frustum_no(DFrustum, perspective_from_edges(-1, 1, 1, -1, 1, 100));

    sphere :: (x: float64, y: float64, z: float64, radius: float64) -> DSphere3 {
        return .{ DVec3.{ x, y, z }, radius };
    }

    expect(!overlaps(a, sphere(0, 0, 0, 0)) && !overlaps(a, sphere(0, 0, 0, 0.9)) && overlaps(a, sphere(0, 0, 0, 1.1)), "at the origin");
    expect(overlaps(a, sphere(0, 0, -50, 0)) && overlaps(a, sphere(0, 0, -1.001, 0)) && overlaps(a, sphere(-1, -1, -1.001, 0)), "inside");
    expect(!overlaps(a, sphere(-1.1, -1.1, -1.001, 0)) && overlaps(a, sphere(-1.1, -1.1, -1.001, 0.5)), "left bottom, near");
    expect(overlaps(a, sphere(1, 1, -1.001, 0)) && !overlaps(a, sphere(1.1, 1.1, -1.001, 0)) && overlaps(a, sphere(1.1, 1.1, -1.001, 0.5)), "right top, near");
    expect(overlaps(a, sphere(0, 0, -99.999, 0)) && overlaps(a, sphere(-99.999, -99.999, -99.999, 0)), "far, inside");
    expect(!overlaps(a, sphere(-100.1, -100.1, -100.1, 0)) && overlaps(a, sphere(-100.1, -100.1, -100.1, 0.5)), "far, left bottom");
    expect(overlaps(a, sphere(99.999, 99.999, -99.999, 0)) && !overlaps(a, sphere(100.1, 100.1, -100.1, 0)) && overlaps(a, sphere(100.1, 100.1, -100.1, 0.2)), "far, right top");
    expect(!overlaps(a, sphere(0, 0, -101, 0)) && overlaps(a, sphere(0, 0, -101, 1.1)), "past the far plane");
} @test

three_frustum_intersects_box :: () {
    a := frustum_no(DFrustum, perspective_from_edges(-1, 1, 1, -1, 1, 100));
    box := DAabb3.{ DVec3.ZERO, DVec3.ONE };

    expect(!overlaps(a, box), "no intersection");

    // A margin keeps the box off the frustum's edge, where rounding decides.
    shift := DVec3.{ -1.000001, -1.000001, -1.000001 };

    expect(overlaps(a, DAabb3.{ box.min + shift, box.max + shift }), "a box that reaches into the frustum");
} @test

// ---- Line3.tests.js ----

three_segment_measures_and_closest_point :: () {
    a := Segment3.{ ZERO3, TWO3 };

    expect(point_at(a, 0.5) == ONE3 && a.b - a.a == TWO3, "getCenter and delta");

    expect(distance(Segment3.{ ZERO3, ZERO3 }.a, Segment3.{ ZERO3, ZERO3 }.b) == 0, "a zero length segment");
    expect(approx_equal(length_squared(ONE3), 3, 1.0e-6) && approx_equal(length_squared(TWO3), 12, 1.0e-5), "distanceSq");

    at := Segment3.{ ONE3, Vec3.{ 1, 1, 2 } };

    expect(approx_equal(point_at(at, -1), Vec3.{ 1, 1, 0 }, 1.0e-4) && approx_equal(point_at(at, 0), ONE3, 1.0e-4), "at");
    expect(approx_equal(point_at(at, 1), Vec3.{ 1, 1, 2 }, 1.0e-4) && approx_equal(point_at(at, 2), Vec3.{ 1, 1, 3 }, 1.0e-4), "at, beyond");

    expect(approx_equal(closest_point(at, ZERO3), ONE3, 1.0e-4), "closestPointToPoint, clamped before the start");
    expect(approx_equal(closest_point(at, Vec3.{ 1, 1, 5 }), Vec3.{ 1, 1, 2 }, 1.0e-4), "clamped past the end");
    expect(approx_equal(closest_point(at, ONE3), ONE3, 1.0e-4), "exactly on the segment");

    pinched := Segment3.{ ONE3, ONE3 };

    expect(approx_equal(closest_point(pinched, ZERO3), ONE3, 1.0e-4), "a degenerate segment");
} @test

three_segment_distance_between_segments :: () {
    // Each case is two segments and the squared distance between them.
    Case :: struct {
        a: Segment3;
        b: Segment3;
        squared: float32;
    }

    cases := Case.[
        .{ .{ ZERO3, Vec3.{ 2, 0, 0 } }, .{ Vec3.{ 1, 10, 0 }, Vec3.{ 1, -2, 0 } }, 0 },
        // Parallel lines.
        .{ .{ ZERO3, Vec3.{ 2, 0, 0 } }, .{ Vec3.{ -2, 0, 2 }, Vec3.{ 20, 0, 2 } }, 4 },
        // The closest point on lines from one side is out of the segment.
        .{ .{ Vec3.{ 0, 4, 0 }, Vec3.{ 2, 2, 0 } }, .{ ZERO3, Vec3.{ 4, 0, 0 } }, 4 },
        // ... from the other side.
        .{ .{ Vec3.{ 0, 4, 0 }, Vec3.{ 3, 1, 0 } }, .{ ZERO3, Vec3.X }, 4.5 },
        // ... from both sides.
        .{ .{ Vec3.{ 0, 4, 0 }, Vec3.{ 2, 2, 0 } }, .{ ZERO3, Vec3.X }, 5 },
        // Skew lines.
        .{ .{ Vec3.{ 4, 0, 0 }, Vec3.{ -4, 0, 0 } }, .{ Vec3.{ 0, 4, 0 }, Vec3.{ 0, 0, 4 } }, 8 },
        // Both segments are points.
        .{ .{ ONE3, ONE3 }, .{ TWO3, TWO3 }, 3 },
    ];

    for cases {
        gap := distance_between(it.a, it.b);

        expect(approx_equal(gap * gap, it.squared, 1.0e-4), tprint("case %: squared distance % expected %", it_index, gap * gap, it.squared));
    }

    p, q := closest_points(Segment3.{ ONE3, ONE3 }, Segment3.{ TWO3, TWO3 });

    expect(p == ONE3 && q == TWO3, "the closest points of two points");
} @test
