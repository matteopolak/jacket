// Batch math over structure-of-arrays data with `Extensions/SIMD`: four lanes at a time, then a
// scalar tail. The renderer culls with these, physics' broadphase tests boxes with them.

// Bounding spheres stored as four parallel arrays, so four spheres load as four vectors.
//
// ```jai
// spheres: Sphere_Soa;
// add(*spheres, Vec3.{ 0, 0, -5 }, 1);
// assert(spheres.count == 1);
// reset(*spheres);
// ```
Sphere_Soa :: struct {
    x: [..] float;
    y: [..] float;
    z: [..] float;
    radius: [..] float;
    count: int;
}

// Appends one sphere.
add :: (s: *Sphere_Soa, center: Vec3, radius: float) {
    array_add(*s.x, center.x);
    array_add(*s.y, center.y);
    array_add(*s.z, center.z);
    array_add(*s.radius, radius);
    s.count += 1;
}

// Empties the arrays but keeps their memory.
reset :: (s: *Sphere_Soa) {
    s.x.count = 0;
    s.y.count = 0;
    s.z.count = 0;
    s.radius.count = 0;
    s.count = 0;
}

// Releases the arrays.
free :: (s: *Sphere_Soa) {
    array_free(s.x);
    array_free(s.y);
    array_free(s.z);
    array_free(s.radius);
    s.* = .{};
}

// Writes 1 into `visible[i]` for each sphere at least partly inside the frustum and 0 for the rest,
// four spheres per step. Returns how many are visible. `visible` must have `spheres.count` items.
//
// ```jai
// spheres: Sphere_Soa;
// defer free(*spheres);
// add(*spheres, Vec3.{ 0, 0, -5 }, 1);
// add(*spheres, Vec3.{ 0, 0, 5 }, 1);
// f := frustum_zo(Frustum, perspective_infinite_reverse_rh_zo(Mat4, PI / 2, 1, 0.1));
// visible: [2] u8;
// assert(cull_spheres(f, *spheres, visible) == 1 && visible[0] == 1 && visible[1] == 0);
// ```
cull_spheres :: (f: Frustum, spheres: *Sphere_Soa, visible: [] u8) -> int {
    using SIMD;
    assert(visible.count >= spheres.count);

    // The same sums as Geometry's sphere test, `dot(center, normal) + radius * length(normal) >=
    // offset` for every plane, so both give the same bits.
    px, py, pz, pl, po: [6] f32x4;

    for p, i: f.planes {
        px[i] = splat(f32x4, p.normal.x);
        py[i] = splat(f32x4, p.normal.y);
        pz[i] = splat(f32x4, p.normal.z);
        pl[i] = splat(f32x4, length(p.normal));
        po[i] = splat(f32x4, p.offset);
    }

    total := 0;
    i := 0;

    while i + 4 <= spheres.count {
        x := load(f32x4, spheres.x.data + i);
        y := load(f32x4, spheres.y.data + i);
        z := load(f32x4, spheres.z.data + i);
        r := load(f32x4, spheres.radius.data + i);
        inside := ge(x * px[0] + y * py[0] + z * pz[0] + r * pl[0], po[0]);

        for plane: 1..5 inside = inside & ge(x * px[plane] + y * py[plane] + z * pz[plane] + r * pl[plane], po[plane]);

        bits := to_bits(inside);

        for lane: 0..3 {
            v := cast(u8) ((bits >> cast(u64) lane) & 1);
            visible[i + lane] = v;
            total += v;
        }

        i += 4;
    }

    while i < spheres.count {
        v := overlaps(f, Sphere3.{ .{ spheres.x[i], spheres.y[i], spheres.z[i] }, spheres.radius[i] });
        visible[i] = xx v;
        total += xx v;
        i += 1;
    }

    return total;
}

// Scalar reference for `cull_spheres`, kept for tests and the benchmark that counts the work SIMD
// saves.
cull_spheres_scalar :: (f: Frustum, spheres: *Sphere_Soa, visible: [] u8) -> int {
    total := 0;

    for i: 0..spheres.count - 1 {
        v := overlaps(f, Sphere3.{ .{ spheres.x[i], spheres.y[i], spheres.z[i] }, spheres.radius[i] });
        visible[i] = xx v;
        total += xx v;
    }

    return total;
}

// Tests one box against many boxes stored as min/max arrays, four at a time; writes the indices
// that overlap into `out` and returns how many. Physics' broadphase uses it for leaf batches.
//
// ```jai
// minx := float.[0, 5];
// miny := float.[0, 5];
// minz := float.[0, 5];
// maxx := float.[1, 6];
// maxy := float.[1, 6];
// maxz := float.[1, 6];
// out: [2] s32;
// n := overlap_boxes(Aabb3.{ Vec3.{ 0.5, 0.5, 0.5 }, Vec3.{ 2, 2, 2 } }, minx, miny, minz, maxx, maxy, maxz, out);
// assert(n == 1 && out[0] == 0);
// ```
overlap_boxes :: (box: Aabb3, min_x: [] float, min_y: [] float, min_z: [] float, max_x: [] float, max_y: [] float, max_z: [] float, out: [] s32) -> int {
    using SIMD;

    bminx := splat(f32x4, box.min.x);
    bmaxx := splat(f32x4, box.max.x);
    bminy := splat(f32x4, box.min.y);
    bmaxy := splat(f32x4, box.max.y);
    bminz := splat(f32x4, box.min.z);
    bmaxz := splat(f32x4, box.max.z);

    count := min_x.count;
    found := 0;
    i := 0;

    while i + 4 <= count {
        hit := le(load(f32x4, min_x.data + i), bmaxx) & ge(load(f32x4, max_x.data + i), bminx)
             & le(load(f32x4, min_y.data + i), bmaxy) & ge(load(f32x4, max_y.data + i), bminy)
             & le(load(f32x4, min_z.data + i), bmaxz) & ge(load(f32x4, max_z.data + i), bminz);
        bits := to_bits(hit);

        for lane: 0..3 if (bits >> cast(u64) lane) & 1 {
            if found < out.count out[found] = cast(s32) (i + lane);
            found += 1;
        }

        i += 4;
    }

    while i < count {
        other := Aabb3.{ .{ min_x[i], min_y[i], min_z[i] }, .{ max_x[i], max_y[i], max_z[i] } };

        if overlaps(box, other) {
            if found < out.count out[found] = cast(s32) i;
            found += 1;
        }

        i += 1;
    }

    return found;
}
