#scope_module

// Queries: rays, shape casts and overlap tests against the world, and the sweeps that continuous
// collision uses.

// Ray3 against a sphere in its own space: distance, normal.
ray_vs_sphere_local :: (o: Vec3, d: Vec3, r: float, max_t: float) -> bool, float, Vec3 {
    b := dot(o, d);
    c := dot(o, o) - r * r;

    if c <= 0 return true, 0, -d;
    if b > 0 return false, 0, .{};

    disc := b * b - c;
    if disc < 0 return false, 0, .{};

    t := -b - sqrt(disc);
    if t > max_t return false, 0, .{};

    return true, t, vnorm(o + d * t);
}

// Ray3 against a convex polyhedron in its own space (Cyrus-Beck): distance, normal, face.
ray_vs_poly_local :: (poly: *Poly, o: Vec3, d: Vec3, max_t: float) -> bool, float, Vec3, s32 {
    t_in := -FLT_BIG;
    t_out := FLT_BIG;
    face: s32 = -1;
    normal: Vec3;

    for n, f: poly.face_normal {
        dist := dot(n, o) - poly.face_offset[f];
        denom := dot(n, d);

        if abs(denom) < 0.0000001 {
            if dist > 0 return false, 0, .{}, -1;
            continue;
        }

        t := -dist / denom;

        if denom < 0 {
            if t > t_in {
                t_in = t;
                face = cast(s32) f;
                normal = n;
            }
        } else {
            t_out = min(t_out, t);
        }

        if t_in > t_out return false, 0, .{}, -1;
    }

    if t_out < 0 return false, 0, .{}, -1;
    if t_in < 0 return true, 0, -d, -1;
    if t_in > max_t return false, 0, .{}, -1;

    return true, t_in, normal, face;
}

// Ray3 against a capsule (axis y) in its own space.
ray_vs_capsule_local :: (o: Vec3, d: Vec3, r: float, hh: float, max_t: float) -> bool, float, Vec3 {
    best := FLT_BIG;
    normal: Vec3;

    // Side of the cylinder.
    a := d.x * d.x + d.z * d.z;

    if a > 0.0000001 {
        b := o.x * d.x + o.z * d.z;
        c := o.x * o.x + o.z * o.z - r * r;

        if c <= 0 && abs(o.y) <= hh return true, 0, -d;

        disc := b * b - a * c;
        if disc >= 0 {
            t := (-b - sqrt(disc)) / a;
            y := o.y + d.y * t;

            if t >= 0 && abs(y) <= hh && t < best {
                best = t;
                normal = vnorm(.{ o.x + d.x * t, 0, o.z + d.z * t });
            }
        }
    }

    for sgn: float.[-1, 1] {
        hit, t, n := ray_vs_sphere_local(o - Vec3.{ 0, sgn * hh, 0 }, d, r, max_t);

        if hit && t < best {
            // Only the cap half of the sphere belongs to the capsule.
            p_y := o.y + d.y * t;

            if t == 0 return true, 0, -d;

            if p_y * sgn >= hh - 0.00001 {
                best = t;
                normal = n;
            }
        }
    }

    if best > max_t return false, 0, .{};

    return true, best, normal;
}

// Ray3 against a triangle mesh in its own space: distance, normal, triangle id.
ray_vs_mesh_local :: (mesh: *Mesh_Data, o: Vec3, d: Vec3, max_t: float) -> bool, float, Vec3, s32 {
    if mesh.nodes.count == 0 || mesh.tri_a.count == 0 return false, 0, .{}, -1;

    ray := Ray3.{ o, d };
    best := max_t;
    found := false;
    normal: Vec3;
    tri: s32 = -1;

    stack: [64] s32;
    top := 1;

    stack[0] = 0;

    while top > 0 {
        top -= 1;
        node := mesh.nodes[stack[top]];
        _, near := raycast(ray, node.box, best);

        if !near continue;

        if node.count == 0 {
            stack[top] = node.first;
            top += 1;
            stack[top] = node.first + 1;
            top += 1;
            continue;
        }

        for k: node.first..node.first + node.count - 1 {
            a := mesh.verts[mesh.tri_a[k]];
            b := mesh.verts[mesh.tri_b[k]];
            c := mesh.verts[mesh.tri_c[k]];
            // Two-sided: a triangle is hit from either side.
            hit, ok := raycast(ray, Triangle3.{ a, b, c }, best);

            if ok && (hit.distance < best || (hit.distance == best && mesh.tri_id[k] < tri)) {
                best = hit.distance;
                found = true;
                tri = mesh.tri_id[k];
                n := vnorm(cross(b - a, c - a));

                normal = ifx dot(n, d) > 0 then -n else n;
            }
        }
    }

    return found, best, normal, tri;
}

// Ray3 against a heightfield in its own space, walking the grid cell by cell.
ray_vs_heightfield_local :: (shape: *Shape, o: Vec3, d: Vec3, max_t: float) -> bool, float, Vec3, s32 {
    h := *shape.height;
    ray := Ray3.{ o, d };
    enter, inside := raycast(ray, inflate(shape.bounds, 0.0001), max_t);

    if !inside return false, 0, .{}, -1;

    t_enter := enter.distance;

    cx := (o.x + d.x * t_enter) / h.cell;
    cz := (o.z + d.z * t_enter) / h.cell;
    ix := clamp(cast(s32) floor(cx), 0, h.nx - 2);
    iz := clamp(cast(s32) floor(cz), 0, h.nz - 2);

    step_x: s32 = ifx d.x > 0 then cast(s32) 1 else cast(s32) -1;
    step_z: s32 = ifx d.z > 0 then cast(s32) 1 else cast(s32) -1;
    inv_x := ifx abs(d.x) > 0.0000001 then 1 / abs(d.x) else FLT_BIG;
    inv_z := ifx abs(d.z) > 0.0000001 then 1 / abs(d.z) else FLT_BIG;

    next_x := ifx d.x > 0 then (ix + 1) * h.cell else ix * h.cell;
    next_z := ifx d.z > 0 then (iz + 1) * h.cell else iz * h.cell;
    t_x := ifx abs(d.x) > 0.0000001 then (next_x - o.x) / d.x else FLT_BIG;
    t_z := ifx abs(d.z) > 0.0000001 then (next_z - o.z) / d.z else FLT_BIG;
    dt_x := h.cell * inv_x;
    dt_z := h.cell * inv_z;

    best := max_t;
    found := false;
    normal: Vec3;
    feature: s32 = -1;

    while ix >= 0 && ix <= h.nx - 2 && iz >= 0 && iz <= h.nz - 2 {
        cell := iz * (h.nx - 1) + ix;

        for tri: cell * 2..cell * 2 + 1 {
            a, b, c := shape_triangle(shape, tri);
            hit, ok := raycast(ray, Triangle3.{ a, b, c }, best);

            if ok && hit.distance < best {
                best = hit.distance;
                found = true;
                feature = tri;
                n := vnorm(cross(b - a, c - a));

                normal = ifx dot(n, d) > 0 then -n else n;
            }
        }

        // Anything found before the walk leaves this cell is final.
        if found && best <= min(t_x, t_z) break;

        if t_x < t_z {
            if t_x > best break;
            ix += step_x;
            t_x += dt_x;
        } else {
            if t_z > best break;
            iz += step_z;
            t_z += dt_z;
        }
    }

    return found, best, normal, feature;
}

// Ray3 against a shape placed at `pos`, `rot`.
ray_vs_shape :: (shape: *Shape, pos: Vec3, rot: Quat, ray: Ray3, max_t: float) -> Ray_Hit {
    o := conjugate(rot) * (ray.origin - pos);
    d := conjugate(rot) * ray.direction;
    return ray_vs_shape_local(shape, o, d, max_t, rot);
}

// Ray3 against a shape in its own space; normals come out rotated by `rot`.
ray_vs_shape_local :: (shape: *Shape, o: Vec3, d: Vec3, max_t: float, rot: Quat) -> Ray_Hit {
    hit: bool;
    t: float;
    n: Vec3;
    feature: s32 = -1;

    if shape.type == {
        case .SPHERE;
            hit, t, n = ray_vs_sphere_local(o, d, shape.radius, max_t);
        case .BOX; #through;
        case .HULL;
            hit, t, n, feature = ray_vs_poly_local(*shape.poly, o, d, max_t);
        case .CAPSULE;
            hit, t, n = ray_vs_capsule_local(o, d, shape.radius, shape.half_height, max_t);
        case .MESH;
            hit, t, n, feature = ray_vs_mesh_local(*shape.mesh, o, d, max_t);
        case .HEIGHTFIELD;
            hit, t, n, feature = ray_vs_heightfield_local(shape, o, d, max_t);
        case .COMPOUND;
            best: Ray_Hit;
            best.distance = max_t;

            for c, i: shape.children {
                lo := conjugate(c.rotation) * (o - c.position);
                ld := conjugate(c.rotation) * d;
                r := ray_vs_shape_local(c.shape, lo, ld, best.distance, c.rotation);

                if r.hit && (!best.hit || r.distance < best.distance) {
                    best = r;
                    best.normal = c.rotation * r.normal;
                    best.feature = cast(s32) i;
                }
            }

            best.normal = rot * best.normal;

            return best;
    }

    r: Ray_Hit;
    if !hit return r;

    r.hit = true;
    r.distance = t;
    r.normal = rot * n;
    r.feature = feature;
    r.point = o + d * t;

    return r;
}

// Whether `filter` lets a query touch body `i`.
filter_passes :: (world: *Physics_World, filter: Query_Filter, i: s32) -> bool {
    s := *world.bodies;
    if (s.layer[i] & filter.mask) == 0 return false;
    if !filter.include_sensors && (s.flags[i] & .SENSOR) return false;
    if filter.exclude.generation != 0 && s.id[i] == filter.exclude return false;

    return true;
}

#scope_export

// The closest thing the ray hits within `max_distance`.
//
// ```jai
// hit := raycast(world, .{ origin = .{ 0, 10, 0 }, direction = .{ 0, -1, 0 } }, 100, .{});
// if hit.hit print("hit body at %\n", hit.point);
// ```
raycast :: (world: *Physics_World, ray: Ray3, max_distance: float, filter := Query_Filter.{}) -> Ray_Hit {
    search := Ray_Search.{ world = world, filter = filter, best_slot = 0xFFFF_FFFF };

    search.best.distance = max_distance;
    raycast(*world.tree, ray, nearest_body, *search, max_distance);

    if !search.best.hit search.best.distance = 0;

    return search.best;
}

// Appends every body the ray hits within `max_distance` to `out`, nearest first.
raycast_all :: (world: *Physics_World, ray: Ray3, max_distance: float, filter: Query_Filter, out: *[..] Ray_Hit) {
    start := out.count;
    search := Ray_Search.{ world = world, filter = filter, out = out };

    search.best.distance = max_distance;
    raycast(*world.tree, ray, every_body, *search, max_distance);

    // Nearest first; ties by body slot, so the order never depends on the tree's layout.
    for k: start + 1..out.count - 1 {
        v := out.*[k];
        j := k - 1;

        while j >= start && (out.*[j].distance > v.distance || (out.*[j].distance == v.distance && out.*[j].body.index > v.body.index)) {
            out.*[j + 1] = out.*[j];
            j -= 1;
        }

        out.*[j + 1] = v;
    }
}

#scope_module

// What `raycast` and `raycast_all` carry through the tree's ray cast.
Ray_Search :: struct {
    world: *Physics_World;
    filter: Query_Filter;
    best: Ray_Hit; // `distance` is the farthest hit worth finding
    best_slot: u32;
    out: *[..] Ray_Hit; // raycast_all: every hit
}

// The ray against body `slot`'s shape, if the filter lets it through.
ray_vs_body :: (search: *Ray_Search, slot: u32, ray: Ray3) -> Ray_Hit {
    world := search.world;
    s := *world.bodies;
    i := world.slot_dense[slot];

    if !filter_passes(world, search.filter, i) return .{};

    r := ray_vs_shape(get_shape(world, s.shape[i]), s.origin[i], s.rot[i], ray, search.best.distance);
    if !r.hit return r;

    r.body = s.id[i];
    r.point = ray.origin + ray.direction * r.distance;

    return r;
}

// Keeps the nearest hit, the lower body slot on a tie, so the answer never depends on the tree.
nearest_body :: (handle: s32, ray: Ray3, limit: float32, data: *void) -> float32, bool {
    search := cast(*Ray_Search) data;
    slot := cast(u32) handle;
    r := ray_vs_body(search, slot, ray);

    if !r.hit return 0, false;

    best := *search.best;

    if !best.hit || r.distance < best.distance || (r.distance == best.distance && slot < search.best_slot) {
        best.* = r;
        search.best_slot = slot;
    }

    return r.distance, true;
}

// Collects every hit; it reports none to the tree, so nothing within the limit is skipped.
every_body :: (handle: s32, ray: Ray3, limit: float32, data: *void) -> float32, bool {
    search := cast(*Ray_Search) data;
    r := ray_vs_body(search, cast(u32) handle, ray);

    if r.hit array_add(search.out, r);

    return 0, false;
}

// The result of sweeping one shape along a line.
Sweep_Result :: struct {
    hit: bool;
    t: float; // fraction of the displacement
    normal: Vec3; // from the target towards the moving shape
}

// Sweeps `moving` along `disp` against `target` by conservative advancement: step forward by the
// gap divided by the closing speed until they touch or the sweep ends.
sweep_cores :: (moving: Core, disp: Vec3, target: *Core) -> Sweep_Result {
    r: Sweep_Result;
    m := moving;
    t := 0.0;

    for 0..47 {
        m.offset = disp * t;
        g := gjk(*m, target);

        if g.intersect {
            r.hit = true;
            r.t = t;
            r.normal = -vnorm(disp);

            if t == 0 {
                e := epa(*m, target, g.simplex);
                if e.ok r.normal = -e.normal;
            }

            return r;
        }

        gap := g.distance - m.radius - target.radius;
        dir := (g.point_b - g.point_a) * (1 / g.distance);

        if gap < 0.0002 {
            r.hit = true;
            r.t = t;
            r.normal = -dir;
            return r;
        }

        closing := dot(disp, dir);
        if closing <= 0.000001 return r;

        t += gap / closing;
        if t > 1 return r;
    }

    return r;
}

// Sweeps a placed shape along `disp` against a placed shape (either may be a compound or a soup).
sweep_shapes :: (world: *Physics_World, moving: Shape_Inst, disp: Vec3, target: Shape_Inst) -> Sweep_Result {
    best: Sweep_Result;
    best.t = 2;

    if moving.shape.type == .COMPOUND {
        for c: moving.shape.children {
            inst := Shape_Inst.{ c.shape, moving.pos + moving.rot * c.position, moving.rot * c.rotation };
            r := sweep_shapes(world, inst, disp, target);
            if r.hit && r.t < best.t best = r;
        }

        return best;
    }

    if target.shape.type == .COMPOUND {
        for c: target.shape.children {
            inst := Shape_Inst.{ c.shape, target.pos + target.rot * c.position, target.rot * c.rotation };
            r := sweep_shapes(world, moving, disp, inst);
            if r.hit && r.t < best.t best = r;
        }

        return best;
    }

    mbuf: [MAX_POLY_VERTS] Vec3;
    tbuf: [MAX_POLY_VERTS] Vec3;
    mcore := make_core(moving.shape, moving.pos, moving.rot, *mbuf);

    if is_soup(target.shape) {
        lp := conjugate(target.rot) * (moving.pos - target.pos);
        lq := conjugate(target.rot) * moving.rot;
        ld := conjugate(target.rot) * disp;
        mbox := shape_world_box(moving.shape, lp, lq);
        swept := merge(mbox, Aabb3.{ mbox.min + ld, mbox.max + ld });

        start := world.tri_ids.count;
        tested: s32;

        query_triangles(target.shape, inflate(swept, 0.01), *world.tri_ids, *tested, *world.allocs);
        end := world.tri_ids.count;

        for k: start..end - 1 {
            a, b, c := shape_triangle(target.shape, world.tri_ids[k]);
            tcore := make_triangle_core(
                target.pos + target.rot * a,
                target.pos + target.rot * b,
                target.pos + target.rot * c, *tbuf);
            r := sweep_cores(mcore, disp, *tcore);

            if r.hit && r.t < best.t best = r;
        }

        world.tri_ids.count = start;

        return best;
    }

    tcore := make_core(target.shape, target.pos, target.rot, *tbuf);

    return sweep_cores(mcore, disp, *tcore);
}

#scope_export

// Casts a convex shape along `direction` for `distance` and reports the first body it touches.
//
// ```jai
// ball := create_shape_sphere(world, 0.3);
// hit := shape_cast(world, ball, .{ position = .{ 0, 5, 0 } }, .{ 0, -1, 0 }, 10, .{});
// ```
shape_cast :: (world: *Physics_World, shape_id: Shape_Id, start: Transform, direction: Vec3, distance: float, filter := Query_Filter.{}) -> Cast_Hit {
    result: Cast_Hit;
    shape := get_shape(world, shape_id);

    if !shape || distance <= 0 return result;

    dir := vnorm(direction);
    disp := dir * distance;
    s := *world.bodies;

    mbox := shape_world_box(shape, start.position, start.rotation);
    swept := merge(mbox, Aabb3.{ mbox.min + disp, mbox.max + disp });

    world.query_hits.count = 0;
    query_tree(world, swept);
    sort_s32(world.query_hits);

    best_t := FLT_BIG;
    moving := Shape_Inst.{ shape, start.position, start.rotation };

    for slot: world.query_hits {
        i := world.slot_dense[slot];
        if !filter_passes(world, filter, i) continue;

        target := Shape_Inst.{ get_shape(world, s.shape[i]), s.origin[i], s.rot[i] };
        r := sweep_shapes(world, moving, disp, target);

        if r.hit && r.t < best_t {
            best_t = r.t;
            result.hit = true;
            result.body = s.id[i];
            result.distance = r.t * distance;
            result.normal = r.normal;
            result.point = start.position + disp * r.t;
        }
    }

    return result;
}

#scope_module

// Whether the pieces of two placed shapes overlap (either may be compound or a soup).
shapes_overlap :: (world: *Physics_World, a: Shape_Inst, b: Shape_Inst) -> bool {
    if a.shape.type == .COMPOUND {
        for c: a.shape.children {
            inst := Shape_Inst.{ c.shape, a.pos + a.rot * c.position, a.rot * c.rotation };
            if shapes_overlap(world, inst, b) return true;
        }

        return false;
    }

    if b.shape.type == .COMPOUND {
        for c: b.shape.children {
            inst := Shape_Inst.{ c.shape, b.pos + b.rot * c.position, b.rot * c.rotation };
            if shapes_overlap(world, a, inst) return true;
        }

        return false;
    }

    abuf: [MAX_POLY_VERTS] Vec3;
    bbuf: [MAX_POLY_VERTS] Vec3;

    if is_soup(a.shape) || is_soup(b.shape) {
        soup := ifx is_soup(a.shape) then a else b;
        other := ifx is_soup(a.shape) then b else a;

        if is_soup(other.shape) return false;

        lp := conjugate(soup.rot) * (other.pos - soup.pos);
        lq := conjugate(soup.rot) * other.rot;
        box := shape_world_box(other.shape, lp, lq);

        start := world.tri_ids.count;
        tested: s32;

        query_triangles(soup.shape, box, *world.tri_ids, *tested, *world.allocs);
        end := world.tri_ids.count;
        found := false;
        core := make_core(other.shape, other.pos, other.rot, *abuf);

        for k: start..end - 1 {
            x, y, z := shape_triangle(soup.shape, world.tri_ids[k]);
            tcore := make_triangle_core(
                soup.pos + soup.rot * x, soup.pos + soup.rot * y, soup.pos + soup.rot * z, *bbuf);

            if cores_overlap(*core, *tcore) {
                found = true;
                break;
            }
        }

        world.tri_ids.count = start;

        return found;
    }

    ca := make_core(a.shape, a.pos, a.rot, *abuf);
    cb := make_core(b.shape, b.pos, b.rot, *bbuf);

    return cores_overlap(*ca, *cb);
}

#scope_export

// Appends to `out` the bodies that overlap the shape placed at `transform`, in body-slot order.
//
// ```jai
// zone := create_shape_sphere(world, 3);
// found: [..] Body_Id;
// overlap(world, zone, .{ position = .{ 0, 1, 0 } }, .{}, *found);
// ```
overlap :: (world: *Physics_World, shape_id: Shape_Id, transform: Transform, filter: Query_Filter, out: *[..] Body_Id) {
    shape := get_shape(world, shape_id);
    if !shape return;

    s := *world.bodies;
    box := shape_world_box(shape, transform.position, transform.rotation);

    world.query_hits.count = 0;
    query_tree(world, box);
    sort_s32(world.query_hits);

    mine := Shape_Inst.{ shape, transform.position, transform.rotation };

    for slot: world.query_hits {
        i := world.slot_dense[slot];
        if !filter_passes(world, filter, i) continue;
        if !overlaps(box, s.box[i]) continue;

        theirs := Shape_Inst.{ get_shape(world, s.shape[i]), s.origin[i], s.rot[i] };
        if shapes_overlap(world, mine, theirs) array_add(out, s.id[i]);
    }
}

#scope_module

// Sweeps body `i`'s shape from `start_com` along `disp` against the other solid bodies.
ccd_sweep :: (world: *Physics_World, i: s32, start_com: Vec3, disp: Vec3) -> Cast_Hit {
    s := *world.bodies;
    shape := get_shape(world, s.shape[i]);
    origin := start_com - (s.rot[i] * s.com_local[i]);
    moving := Shape_Inst.{ shape, origin, s.rot[i] };

    mbox := shape_world_box(shape, origin, s.rot[i]);
    swept := merge(mbox, Aabb3.{ mbox.min + disp, mbox.max + disp });

    world.query_hits.count = 0;
    query_tree(world, swept);
    sort_s32(world.query_hits);

    result: Cast_Hit;
    best_t := FLT_BIG;
    length := vlen(disp);

    for slot: world.query_hits {
        j := world.slot_dense[slot];
        if j == i || (s.flags[j] & .SENSOR) continue;
        if (s.layer[i] & s.mask[j]) == 0 || (s.layer[j] & s.mask[i]) == 0 continue;

        target := Shape_Inst.{ get_shape(world, s.shape[j]), s.origin[j], s.rot[j] };
        r := sweep_shapes(world, moving, disp, target);

        if r.hit && r.t < best_t {
            best_t = r.t;
            result.hit = true;
            result.body = s.id[j];
            result.distance = r.t * length;
            result.normal = r.normal;
        }
    }

    return result;
}
