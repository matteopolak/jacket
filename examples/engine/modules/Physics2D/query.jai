// Spatial queries: ray casts, shape casts, overlap tests and point queries. All of them use the
// broadphase tree to find candidates and exact geometry (ray tests and GJK) to decide. Sensors
// are never hit. `mask` selects layers: a shape is considered if its layer shares a bit with it.
// Queries use the world's scratch buffers, so call them from one thread at a time.

#scope_export

// A ray cast result.
Ray_Hit2D :: struct {
    hit: bool;
    body: Body2D_Id;

    // Where the ray hit and the surface normal there, which faces the ray.
    point: Vec2;
    normal: Vec2;

    // How far along the ray (0 to 1) the hit is; multiply by the ray's length for a distance.
    fraction: float;
}

// A shape cast result.
Cast_Hit2D :: struct {
    hit: bool;
    body: Body2D_Id;

    // The point on the other shape where the swept shape touched it.
    point: Vec2;

    // The surface normal there, pointing towards the swept shape.
    normal: Vec2;

    // How far along the motion (0 to 1) the shape got before touching.
    fraction: float;
}

// Casts a ray from `origin` along `translation` and returns the closest hit. A ray that starts
// inside a shape hits it at fraction 0.
//
// ```jai
// world := create_world();
// defer close_world(world);
// add_body(world, .{ kind = .STATIC, position = Vec2.{ 5, 0 } }, circle_shape(1));
// hit := raycast(world, Vec2.{ 0, 0 }, Vec2.{ 10, 0 });
// assert(hit.hit && abs(hit.fraction - 0.4) < 0.0001);
// ```
raycast :: (w: *World2D, origin: Vec2, translation: Vec2, mask: u32 = 0xffffffff) -> Ray_Hit2D {
    ctx := Ray_Context.{ w = w, origin = origin, translation = translation, mask = mask };
    ctx.best_proxy = -1;
    ctx.best.fraction = 1;
    raycast(*w.tree, .{ origin, translation }, ray_visit, *ctx, 1);

    return ctx.best;
}

// Casts a ray and collects every hit, nearest first, appending to `out` (one per shape piece;
// ties are ordered by proxy id, so results do not depend on the tree's shape).
raycast_all :: (w: *World2D, origin: Vec2, translation: Vec2, out: *[..] Ray_Hit2D, mask: u32 = 0xffffffff) {
    ctx := Ray_Context.{ w = w, origin = origin, translation = translation, mask = mask, all = out };
    ctx.first = out.count;
    raycast(*w.tree, .{ origin, translation }, ray_visit, *ctx, 1);

    // Insertion sort by fraction, then by body slot.
    first := ctx.first;
    for i: first + 1..out.count - 1 {
        key := out.*[i];
        j := i - 1;

        while j >= first && ray_hit_before(key, out.*[j]) {
            out.*[j + 1] = out.*[j];
            j -= 1;
        }

        out.*[j + 1] = key;
    }
}

// Sweeps a convex shape (placed with its origin at `position`, turned by `angle`) along
// `translation` and returns the first thing it touches. A shape that starts touching something
// reports fraction 0.
shape_cast :: (
    w: *World2D,
    shape: Shape2D,
    position: Vec2,
    angle: float,
    translation: Vec2,
    mask: u32 = 0xffffffff
) -> Cast_Hit2D {
    best: Cast_Hit2D;
    best.fraction = 1;
    if shape.kind == .CHAIN return best;

    poly := poly_of(*shape);
    extent: float;

    for 0..poly.count - 1 extent = max(extent, length(poly.v[it]));

    q := rot2(angle);
    xf0 := Xf2D.{ position, q };
    xf1 := Xf2D.{ position + translation, q };
    box := merge(poly_aabb(*poly, xf0), poly_aabb(*poly, xf1));

    query_tree(w, box);
    best_proxy: s32 = -1;

    for proxy: w.query_buf {
        j := w.slot_dense[w.proxies[proxy].slot];
        sj := *w.shape[j];

        if sj.sensor || (sj.layer & mask) == 0 continue;

        other := shape_child_poly(w, xx j, w.proxies[proxy].child);
        xj := body_xf(w, xx j);
        r := sweep_against(*poly, xf0, xf1, extent, *other, xj, 0);

        if r.fraction < best.fraction || (r.fraction == best.fraction && best.hit && proxy < best_proxy) {
            best.hit = true;
            best.fraction = r.fraction;
            best.body = slot_id(w, w.body_slot[j]);
            best.point = r.point_b;
            n := unit2(r.point_a - r.point_b);
            if n.x == 0 && n.y == 0 n = -unit2(translation);

            best.normal = n;
            best_proxy = proxy;
        }
    }

    return best;
}

// What [shape_distance] found.
Distance2D :: struct {
    // The gap between the surfaces; zero when the shapes touch or overlap.
    distance: float;

    // The closest points on each shape's surface (the core points when they overlap).
    point_a: Vec2;
    point_b: Vec2;
}

// The distance between two convex shapes, each placed with its origin at a position and turned by
// an angle. This is the GJK query the narrowphase and shape casts are built on.
//
// ```jai
// d := shape_distance(circle_shape(1), Vec2.{ 0, 0 }, 0, box_shape(1, 1), Vec2.{ 5, 0 }, 0);
// assert(abs(d.distance - 3) < 0.0001);
// ```
shape_distance :: (
    a: Shape2D,
    position_a: Vec2,
    angle_a: float,
    b: Shape2D,
    position_b: Vec2,
    angle_b: float
) -> Distance2D {
    out: Distance2D;
    if a.kind == .CHAIN || b.kind == .CHAIN return out;

    pa := poly_of(*a);
    pb := poly_of(*b);
    g := gjk_distance(*pa, .{ position_a, rot2(angle_a) }, *pb, .{ position_b, rot2(angle_b) });

    out.distance = max(g.distance - pa.radius - pb.radius, 0);
    out.point_a = g.point_a;
    out.point_b = g.point_b;

    if g.distance > 0 {
        n := unit2(g.point_b - g.point_a);
        out.point_a = out.point_a + n * pa.radius;
        out.point_b = out.point_b - n * pb.radius;
    }

    return out;
}

// Appends every body whose shape's box overlaps `box`.
overlap_aabb :: (w: *World2D, box: Aabb2, out: *[..] Body2D_Id, mask: u32 = 0xffffffff) {
    query_tree(w, box);
    first := out.count;

    for proxy: w.query_buf {
        j := w.slot_dense[w.proxies[proxy].slot];
        if (w.shape[j].layer & mask) == 0 continue;

        child := w.proxies[proxy].child;
        if !overlaps(proxy_tight_aabb(w, xx j, child), box) continue;

        add_unique_body(w, out, first, j);
    }
}

// Appends every body whose shape overlaps the given convex shape (placed with its origin at
// `position`, turned by `angle`). Sensors are included, so triggers can be found.
overlap_shape :: (
    w: *World2D,
    shape: Shape2D,
    position: Vec2,
    angle: float,
    out: *[..] Body2D_Id,
    mask: u32 = 0xffffffff
) {
    if shape.kind == .CHAIN return;

    poly := poly_of(*shape);
    xf := Xf2D.{ position, rot2(angle) };
    box := poly_aabb(*poly, xf);

    query_tree(w, box);
    first := out.count;

    for proxy: w.query_buf {
        j := w.slot_dense[w.proxies[proxy].slot];
        if (w.shape[j].layer & mask) == 0 continue;

        other := shape_child_poly(w, xx j, w.proxies[proxy].child);
        g := gjk_distance(*poly, xf, *other, body_xf(w, xx j));

        if g.distance - poly.radius - other.radius > 0 continue;

        add_unique_body(w, out, first, j);
    }
}

// Appends every body whose shape contains the point.
point_query :: (w: *World2D, point: Vec2, out: *[..] Body2D_Id, mask: u32 = 0xffffffff) {
    dot_shape := Shape2D.{ kind = .CIRCLE, count = 1 };
    overlap_shape(w, dot_shape, point, 0, out, mask);
}

#scope_module

Ray_Context :: struct {
    w: *World2D;
    origin: Vec2;
    translation: Vec2;
    mask: u32;
    best: Ray_Hit2D;
    best_proxy: s32;
    all: *[..] Ray_Hit2D;
    first: s64;
}

ray_hit_before :: (a: Ray_Hit2D, b: Ray_Hit2D) -> bool {
    if a.fraction != b.fraction return a.fraction < b.fraction;

    return a.body.index < b.body.index;
}

add_unique_body :: (w: *World2D, out: *[..] Body2D_Id, first: s64, dense: s32) {
    id := slot_id(w, w.body_slot[dense]);

    for k: first..out.count - 1 {
        if out.*[k].index == id.index return;
    }

    array_add(out, id);
}

// The tree's per-proxy test for ray casts, along `ctx.translation` so that distances are
// fractions. It keeps the nearest hit (the lower proxy on a tie) or, for `raycast_all`, every hit,
// reporting none to the tree so that it skips nothing.
ray_visit :: (proxy: s32, ray: Ray2, max_fraction: float, data: *void) -> float, bool {
    ctx := cast(*Ray_Context) data;
    w := ctx.w;
    j := w.slot_dense[w.proxies[proxy].slot];
    s := *w.shape[j];

    if s.sensor || (s.layer & ctx.mask) == 0 return 0, false;

    poly := shape_child_poly(w, xx j, w.proxies[proxy].child);
    xf := body_xf(w, xx j);
    local_origin := rot_apply_inv(xf.q, ctx.origin - xf.p);
    local_translation := rot_apply_inv(xf.q, ctx.translation);
    h := ray_cast_poly(*poly, local_origin, local_translation, max_fraction);

    if !h.hit return 0, false;

    normal := rot_apply(xf.q, h.normal);
    if s.one_sided && dot(normal, rot_apply(xf.q, -poly.n[0])) <= 0 return 0, false;

    point := ctx.origin + ctx.translation * h.fraction;
    hit := Ray_Hit2D.{ true, slot_id(w, w.body_slot[j]), point, normal, h.fraction };

    if ctx.all != null {
        array_add(ctx.all, hit);

        return 0, false;
    }

    tie := hit.fraction == ctx.best.fraction && proxy < ctx.best_proxy;
    if !ctx.best.hit || hit.fraction < ctx.best.fraction || tie {
        ctx.best = hit;
        ctx.best_proxy = proxy;
    }

    return hit.fraction, true;
}
