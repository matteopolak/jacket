// Compares against values computed in Python by tools/conformance/stdlib/geometry.py, in exact
// fractions, which `jacket test` runs into the output directory.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Math";
Env_Output :: #import "Extensions/System";
Env_Output_File :: #import "File";

#insert #run,host Env_Output_File.read_entire_file(Env_Output.output_path("geometry-conformance/expected.jai"));

v3 :: (a: [3] float64) -> Vec3 {
    return .{ cast(float) a[0], cast(float) a[1], cast(float) a[2] };
}

d3 :: (a: [3] float64) -> DVec3 {
    return .{ a[0], a[1], a[2] };
}

v2 :: (a: [2] float64) -> Vec2 {
    return .{ cast(float) a[0], cast(float) a[1] };
}

rays_meet_boxes_where_exact_slab_intervals_say :: () {
    for RAY_BOX_CASES {
        box := Aabb3.{ v3(it.low), v3(it.high) };
        hit, ok := raycast(Ray3.{ v3(it.origin), v3(it.direction) }, box);

        expect(ok == it.hit, tprint("case %: hit % expected %", it_index, ok, it.hit));
        if ok expect(abs(hit.distance - cast(float) it.distance) < 1.0e-5, tprint("case %: distance % expected %", it_index, hit.distance, it.distance));

        dhit, dok := raycast(DRay3.{ d3(it.origin), d3(it.direction) }, DAabb3.{ d3(it.low), d3(it.high) });

        expect(dok == it.hit && (!dok || abs(dhit.distance - it.distance) < 1.0e-12), tprint("case %: float64", it_index));

        // The oriented form of the same box, and its interval.
        obb := to_obb(box);
        _, obb_ok := raycast(Ray3.{ v3(it.origin), v3(it.direction) }, obb);

        expect(obb_ok == it.hit, tprint("case %: oriented box", it_index));
    }
} @test

rays_meet_spheres_where_the_exact_quadratic_says :: () {
    for RAY_SPHERE_CASES {
        s := Sphere3.{ v3(it.center), cast(float) it.radius };
        hit, ok := raycast(Ray3.{ v3(it.origin), v3(it.direction) }, s);
        expect(ok == it.hit, tprint("case %: hit % expected %", it_index, ok, it.hit));
        if ok expect(abs(hit.distance - cast(float) it.distance) < 1.0e-4, tprint("case %: distance % expected %", it_index, hit.distance, it.distance));
    }
} @test

rays_meet_triangles_where_exact_barycentrics_say :: () {
    for RAY_TRIANGLE_CASES {
        t := Triangle3.{ v3(it.a), v3(it.b), v3(it.c) };
        hit, ok := raycast(Ray3.{ v3(it.origin), v3(it.direction) }, t);
        expect(ok == it.hit, tprint("case %: hit % expected %", it_index, ok, it.hit));
        if ok expect(abs(hit.distance - cast(float) it.distance) < 1.0e-5, tprint("case %: distance % expected %", it_index, hit.distance, it.distance));
    }
} @test

boxes_overlap_where_the_intervals_do :: () {
    for BOX_BOX_CASES {
        a := Aabb3.{ v3(it.a_low), v3(it.a_high) };
        b := Aabb3.{ v3(it.b_low), v3(it.b_high) };

        expect(overlaps(a, b) == it.overlap && overlaps(b, a) == it.overlap, tprint("case %: expected %", it_index, it.overlap));
        expect(overlaps(to_obb(a), b) == it.overlap, tprint("case %: oriented box", it_index));
        expect(overlaps(to_obb(a), to_obb(b)) == it.overlap, tprint("case %: two oriented boxes", it_index));
        expect((!it.overlap) || !is_empty(intersection(a, b)), tprint("case %: intersection", it_index));
    }
} @test

spheres_overlap_boxes_where_the_exact_distance_says :: () {
    for SPHERE_BOX_CASES {
        s := Sphere3.{ v3(it.center), cast(float) it.radius };
        box := Aabb3.{ v3(it.low), v3(it.high) };
        expect(overlaps(s, box) == it.overlap && overlaps(box, s) == it.overlap, tprint("case %: expected %", it_index, it.overlap));
        expect(overlaps(s, to_obb(box)) == it.overlap, tprint("case %: oriented box", it_index));
    }
} @test

two_dimensional_segments_meet_where_the_orientation_signs_say :: () {
    for SEGMENT_CASES_2D {
        a := Segment2.{ v2(it.a1), v2(it.b1) };
        b := Segment2.{ v2(it.a2), v2(it.b2) };
        expect(overlaps(a, b) == it.meet && overlaps(b, a) == it.meet, tprint("case %: expected %", it_index, it.meet));
    }
} @test
