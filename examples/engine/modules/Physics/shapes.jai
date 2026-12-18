// Shapes: the geometry bodies collide with. A shape is made once with a `create_shape_*` procedure
// and shared by any number of bodies. All shapes are in their own local space; a body places them.

MAX_POLY_VERTS :: 128;

// What a shape is.
Shape_Type :: enum u8 {
    SPHERE;
    BOX;
    CAPSULE; // a segment along local y with a radius
    HULL;
    MESH;
    HEIGHTFIELD;
    COMPOUND;
}

// A convex polyhedron with its faces and edges. Faces list their vertices counter-clockwise seen
// from outside, so the SAT test can clip against them.
Poly :: struct {
    verts: [..] Vec3;
    edges: [..] Poly_Edge;
    face_normal: [..] Vec3;
    face_offset: [..] float; // dot(normal, p) on the face
    face_start: [..] s32;
    face_count: [..] s32;
    face_index: [..] s32;
}

// An edge of a polyhedron between two vertex indices, with the two faces that share it.
Poly_Edge :: struct {
    a: s32;
    b: s32;
    face_a: s32 = -1;
    face_b: s32 = -1;
}

// One node of a triangle mesh's bounding volume hierarchy. A leaf (`count` > 0) holds triangles
// `first` to `first + count - 1`; an inner node has its two children at `first` and `first + 1`.
Mesh_Node :: struct {
    box: Aabb3;
    first: s32;
    count: s32;
}

// Triangle soup with a BVH. Triangles are stored in leaf order and their boxes as parallel arrays,
// so a leaf is tested against a query box with `overlap_boxes`.
Mesh_Data :: struct {
    verts: [..] Vec3;
    tri_a: [..] s32;
    tri_b: [..] s32;
    tri_c: [..] s32;
    tri_id: [..] s32; // the index the triangle had in the caller's list
    tri_slot: [..] s32; // where the triangle with a given original index is stored
    box_min_x: [..] float;
    box_min_y: [..] float;
    box_min_z: [..] float;
    box_max_x: [..] float;
    box_max_y: [..] float;
    box_max_z: [..] float;
    nodes: [..] Mesh_Node;
}

// A grid of heights. Sample (`ix`, `iz`) is at x = ix * cell, z = iz * cell in shape space.
Height_Data :: struct {
    nx: s32;
    nz: s32;
    cell: float;
    heights: [..] float;
}

// A convex child of a compound shape, placed in the compound's space.
Compound_Child :: struct {
    shape: *Shape;
    position: Vec3;
    rotation: Quat;
}

// Volume, center of mass and inertia tensor about the center, all at density 1.
Mass_Props :: struct {
    volume: float;
    com: Vec3;
    inertia := Mat3.ZERO;
}

// A shape resource.
Shape :: struct {
    type: Shape_Type;
    radius: float;
    half_height: float;
    half_extents: Vec3;
    poly: Poly;
    mesh: Mesh_Data;
    height: Height_Data;
    children: [..] Compound_Child;

    mass: Mass_Props;
    bounds: Aabb3;
    bounding_radius: float;
}

// Whether the shape is a single convex piece (sphere, box, capsule or hull).
is_convex :: (s: *Shape) -> bool {
    return s.type == .SPHERE || s.type == .BOX || s.type == .CAPSULE || s.type == .HULL;
}

// Whether the shape is a triangle soup (mesh or heightfield).
is_soup :: (s: *Shape) -> bool {
    return s.type == .MESH || s.type == .HEIGHTFIELD;
}

// Creates a sphere shape.
//
// ```jai
// world := create_world();
// defer close(world);
// s := create_shape_sphere(world, 0.5);
// ```
create_shape_sphere :: (world: *Physics_World, radius: float) -> Shape_Id {
    s := New(Shape);
    s.type = .SPHERE;
    s.radius = radius;
    s.bounds = .{ .{ -radius, -radius, -radius }, .{ radius, radius, radius } };
    s.bounding_radius = radius;
    s.mass = sphere_mass(radius);

    return register_shape(world, s);
}

// Creates a box shape from its half extents.
create_shape_box :: (world: *Physics_World, half_extents: Vec3) -> Shape_Id {
    s := New(Shape);
    s.type = .BOX;
    s.half_extents = half_extents;
    h := half_extents;

    for i: 0..7 {
        array_add(*s.poly.verts, Vec3.{ ifx i & 1 then h.x else -h.x, ifx i & 2 then h.y else -h.y, ifx i & 4 then h.z else -h.z });
    }

    // Faces: +x -x +y -y +z -z; each listed counter-clockwise from outside.
    faces :: s32.[
        1, 3, 7, 5,
        0, 4, 6, 2,
        2, 6, 7, 3,
        0, 1, 5, 4,
        4, 5, 7, 6,
        0, 2, 3, 1,
    ];
    normals :: Vec3.[.{ 1, 0, 0 }, .{ -1, 0, 0 }, .{ 0, 1, 0 }, .{ 0, -1, 0 }, .{ 0, 0, 1 }, .{ 0, 0, -1 }];

    for f: 0..5 {
        n := normals[f];

        array_add(*s.poly.face_normal, n);
        array_add(*s.poly.face_offset, dot(n, s.poly.verts[faces[f * 4]]));
        array_add(*s.poly.face_start, cast(s32) (f * 4));
        array_add(*s.poly.face_count, cast(s32) 4);
        for k: 0..3 array_add(*s.poly.face_index, faces[f * 4 + k]);
    }

    build_edges(*s.poly);
    s.bounds = .{ -h, h };
    s.bounding_radius = vlen(h);
    s.mass = box_mass(h);

    return register_shape(world, s);
}

// Creates a capsule: a segment of length `2 * half_height` along local y, swept by `radius`.
create_shape_capsule :: (world: *Physics_World, radius: float, half_height: float) -> Shape_Id {
    s := New(Shape);
    s.type = .CAPSULE;
    s.radius = radius;
    s.half_height = half_height;
    s.bounds = .{ .{ -radius, -half_height - radius, -radius }, .{ radius, half_height + radius, radius } };
    s.bounding_radius = half_height + radius;
    s.mass = capsule_mass(radius, half_height);

    return register_shape(world, s);
}

// Creates the convex hull of `points`. Returns an invalid id if they are flat or fewer than four.
// Hulls keep at most `MAX_POLY_VERTS` vertices.
create_shape_hull :: (world: *Physics_World, points: [] Vec3) -> Shape_Id {
    s := New(Shape);
    s.type = .HULL;

    if !build_hull(*s.poly, points) {
        free_poly(*s.poly);
        free(s);
        return .{};
    }

    box: Aabb3;
    for v: s.poly.verts box = merge(box, v);

    s.bounds = box;

    r2 := 0.0;
    for v: s.poly.verts r2 = max(r2, vlen2(v));

    s.bounding_radius = sqrt(r2);
    s.mass = poly_mass(*s.poly);

    return register_shape(world, s);
}

// Creates a triangle mesh with a BVH from vertices and triples of indices. Meshes are for static
// and kinematic bodies; a dynamic body with a mesh gets the mass of its bounding box.
create_shape_mesh :: (world: *Physics_World, vertices: [] Vec3, indices: [] s32) -> Shape_Id {
    s := New(Shape);
    s.type = .MESH;
    build_mesh(*s.mesh, vertices, indices);

    box: Aabb3;
    for v: s.mesh.verts box = merge(box, v);

    s.bounds = box;
    s.bounding_radius = max(vlen(box.min), vlen(box.max));
    s.mass = box_mass(half_extents(box));

    return register_shape(world, s);
}

// Creates a heightfield from `nx * nz` samples (row `iz` first), `cell` apart in x and z.
create_shape_heightfield :: (world: *Physics_World, nx: s32, nz: s32, cell: float, heights: [] float) -> Shape_Id {
    assert(nx >= 2 && nz >= 2 && heights.count >= nx * nz);
    s := New(Shape);
    s.type = .HEIGHTFIELD;
    s.height.nx = nx;
    s.height.nz = nz;
    s.height.cell = cell;
    for i: 0..nx * nz - 1 array_add(*s.height.heights, heights[i]);

    lo := FLT_BIG;
    hi := -FLT_BIG;

    for h: s.height.heights {
        lo = min(lo, h);
        hi = max(hi, h);
    }

    s.bounds = .{ .{ 0, lo, 0 }, .{ (nx - 1) * cell, hi, (nz - 1) * cell } };
    s.bounding_radius = max(vlen(s.bounds.min), vlen(s.bounds.max));
    s.mass = box_mass(half_extents(s.bounds));

    return register_shape(world, s);
}

// A child description for `create_shape_compound`.
Compound_Desc :: struct {
    shape: Shape_Id;
    position: Vec3;
    rotation: Quat;
}

// Creates a compound of convex shapes with local transforms. Its mass properties are the sum of its
// children's.
create_shape_compound :: (world: *Physics_World, children: [] Compound_Desc) -> Shape_Id {
    s := New(Shape);
    s.type = .COMPOUND;

    total_volume := 0.0;
    weighted := Vec3.{};
    box: Aabb3;

    for c: children {
        child := get_shape(world, c.shape);
        if !child || !is_convex(child) continue;

        array_add(*s.children, Compound_Child.{ child, c.position, c.rotation });

        v := child.mass.volume;

        total_volume += v;
        weighted += (c.position + c.rotation * child.mass.com) * v;

        for corner: 0..7 {
            p := Vec3.{
                ifx corner & 1 then child.bounds.max.x else child.bounds.min.x,
                ifx corner & 2 then child.bounds.max.y else child.bounds.min.y,
                ifx corner & 4 then child.bounds.max.z else child.bounds.min.z,
            };

            box = merge(box, c.position + c.rotation * p);
        }
    }

    com: Vec3;
    if total_volume > 0 com = weighted * (1 / total_volume);

    inertia := Mat3.ZERO;

    for c: s.children {
        rot := from_quat(Mat3, c.rotation);
        child_com := c.position + c.rotation * c.shape.mass.com;
        inertia = inertia + mat3_rotated(rot, c.shape.mass.inertia) + mat3_parallel(child_com - com) * c.shape.mass.volume;
    }

    s.mass = .{ total_volume, com, inertia };
    s.bounds = box;
    s.bounding_radius = max(vlen(box.min), vlen(box.max));

    return register_shape(world, s);
}

// Releases a shape's memory. Bodies still using it must be removed first.
destroy_shape_data :: (s: *Shape) {
    free_poly(*s.poly);
    array_free(s.mesh.verts);
    array_free(s.mesh.tri_a);
    array_free(s.mesh.tri_b);
    array_free(s.mesh.tri_c);
    array_free(s.mesh.tri_id);
    array_free(s.mesh.tri_slot);
    array_free(s.mesh.box_min_x);
    array_free(s.mesh.box_min_y);
    array_free(s.mesh.box_min_z);
    array_free(s.mesh.box_max_x);
    array_free(s.mesh.box_max_y);
    array_free(s.mesh.box_max_z);
    array_free(s.mesh.nodes);
    array_free(s.height.heights);
    array_free(s.children);
    free(s);
}

// Releases the arrays of a polyhedron.
free_poly :: (p: *Poly) {
    array_free(p.verts);
    array_free(p.edges);
    array_free(p.face_normal);
    array_free(p.face_offset);
    array_free(p.face_start);
    array_free(p.face_count);
    array_free(p.face_index);
}

#scope_module

register_shape :: (world: *Physics_World, s: *Shape) -> Shape_Id {
    array_add(*world.shapes, s);
    return .{ cast(u32) world.shapes.count };
}

// The shape a handle names, or null.
get_shape :: (world: *Physics_World, id: Shape_Id) -> *Shape {
    if id.index == 0 || id.index > cast(u32) world.shapes.count return null;
    return world.shapes[id.index - 1];
}

// Fills `poly.edges` with each edge of its faces once.
build_edges :: (poly: *Poly) {
    for f: 0..poly.face_normal.count - 1 {
        start := poly.face_start[f];
        n := poly.face_count[f];

        for k: 0..n - 1 {
            a := poly.face_index[start + k];
            b := poly.face_index[start + (k + 1) % n];
            lo := min(a, b);
            hi := max(a, b);

            found := false;

            for *e: poly.edges if e.a == lo && e.b == hi {
                e.face_b = cast(s32) f;
                found = true;
                break;
            }

            if !found array_add(*poly.edges, Poly_Edge.{ lo, hi, cast(s32) f, -1 });
        }
    }
}

sphere_mass :: (r: float) -> Mass_Props {
    v := 4.0 / 3.0 * PI * r * r * r;
    i := 0.4 * v * r * r;
    return .{ v, .{}, diagonal(Mat3, Vec3.{ i, i, i }) };
}

box_mass :: (h: Vec3) -> Mass_Props {
    v := 8 * h.x * h.y * h.z;
    k := v / 3;
    return .{ v, .{}, diagonal(Mat3, Vec3.{ k * (h.y * h.y + h.z * h.z), k * (h.x * h.x + h.z * h.z), k * (h.x * h.x + h.y * h.y) }) };
}

capsule_mass :: (r: float, hh: float) -> Mass_Props {
    cyl := PI * r * r * 2 * hh;
    hemi := 2.0 / 3.0 * PI * r * r * r;
    iy := cyl * r * r * 0.5 + 2 * 0.4 * hemi * r * r;
    side := hh + 3 * r / 8;
    ix := cyl * (r * r / 4 + (2 * hh) * (2 * hh) / 12) + 2 * (0.4 * hemi * r * r + hemi * side * side);

    return .{ cyl + 2 * hemi, .{}, diagonal(Mat3, Vec3.{ ix, iy, ix }) };
}

// Mass properties of a closed polyhedron from tetrahedra spanned with the origin.
poly_mass :: (poly: *Poly) -> Mass_Props {
    volume := 0.0;
    weighted := Vec3.{};
    cov := Mat3.ZERO;

    for f: 0..poly.face_normal.count - 1 {
        start := poly.face_start[f];
        n := poly.face_count[f];
        a := poly.verts[poly.face_index[start]];

        for k: 1..n - 2 {
            b := poly.verts[poly.face_index[start + k]];
            c := poly.verts[poly.face_index[start + k + 1]];
            v := dot(a, cross(b, c)) / 6;
            sum := a + b + c;

            volume += v;
            weighted += sum * (v * 0.25);

            // Integral of x * x^T over the tetrahedron (0, a, b, c).
            m := mat3_outer(a, a) + mat3_outer(b, b) + mat3_outer(c, c) + mat3_outer(sum, sum);

            cov = cov + m * (v / 20);
        }
    }

    if volume < EPSILON return .{};

    com := weighted * (1 / volume);
    about_origin := diagonal(Mat3, Vec3.{ 1, 1, 1 }) * mat3_trace(cov) - cov;
    inertia := about_origin - mat3_parallel(com) * volume;

    return .{ volume, com, inertia };
}

// A face of the working hull while it is built.
Hull_Face :: struct {
    a: s32;
    b: s32;
    c: s32;
    normal: Vec3;
    offset: float;
    alive: bool;
}

// A live triangle face through points `a`, `b`, `c`, counter-clockwise seen from outside.
make_hull_face :: (pts: [] Vec3, a: s32, b: s32, c: s32) -> Hull_Face {
    n := vnorm(cross(pts[b] - pts[a], pts[c] - pts[a]));
    return .{ a, b, c, n, dot(n, pts[a]), true };
}

// Builds the convex hull of `input` into `poly`, merging coplanar triangles into polygon faces.
build_hull :: (poly: *Poly, input: [] Vec3) -> bool {
    if input.count < 4 return false;

    scale := 0.0;
    for p: input scale = max(scale, max(abs(p.x), max(abs(p.y), abs(p.z))));

    eps := max(scale, 1) * 0.00001;

    pts := distinct_points(input, eps);

    defer array_free(pts);

    if pts.count < 4 return false;

    faces: [..] Hull_Face;

    defer array_free(faces);

    corners, ok := initial_tetrahedron(*faces, pts, eps);
    if !ok return false;

    for p, pi: pts {
        if pi == corners[0] || pi == corners[1] || pi == corners[2] || pi == corners[3] continue;
        add_hull_point(*faces, pts, cast(s32) pi, eps);
    }

    merge_hull_faces(poly, pts, faces, eps);

    if poly.verts.count > MAX_POLY_VERTS || poly.face_normal.count > MAX_POLY_FACES return false;
    if poly.face_normal.count < 4 return false;

    build_edges(poly);

    return true;
}

// The points of `input` without near duplicates (closer than `eps`). The caller frees the result.
distinct_points :: (input: [] Vec3, eps: float) -> [..] Vec3 {
    pts: [..] Vec3;

    for p: input {
        dup := false;

        for q: pts if vlen2(p - q) < eps * eps {
            dup = true;
            break;
        }

        if !dup array_add(*pts, p);
    }

    return pts;
}

// Adds the four outward faces of a starting tetrahedron to `faces`: an extreme point pair, then
// the point farthest from their line, then the one farthest from their plane. Returns the four
// corners, or false when the points are all on one plane.
initial_tetrahedron :: (faces: *[..] Hull_Face, pts: [] Vec3, eps: float) -> [4] s32, bool {
    corners: [4] s32;
    i0: s32 = 0;
    i1: s32 = 0;

    for p, i: pts {
        if p.x < pts[i0].x i0 = cast(s32) i;
        if p.x > pts[i1].x i1 = cast(s32) i;
    }

    if i0 == i1 i1 = ifx i0 == 0 then cast(s32) 1 else cast(s32) 0;

    i2: s32 = -1;
    best := 0.0;

    for p, i: pts {
        d := vlen2(cross(p - pts[i0], pts[i1] - pts[i0]));
        if d > best {
            best = d;
            i2 = cast(s32) i;
        }
    }

    if i2 < 0 || best < eps * eps return corners, false;

    n0 := vnorm(cross(pts[i1] - pts[i0], pts[i2] - pts[i0]));
    i3: s32 = -1;

    best = 0;

    for p, i: pts {
        d := abs(dot(n0, p - pts[i0]));
        if d > best {
            best = d;
            i3 = cast(s32) i;
        }
    }

    if i3 < 0 || best < eps return corners, false;

    if dot(n0, pts[i3] - pts[i0]) > 0 {
        swap(*i1, *i2);
    }

    array_add(faces, make_hull_face(pts, i0, i1, i2));
    array_add(faces, make_hull_face(pts, i0, i3, i1));
    array_add(faces, make_hull_face(pts, i1, i3, i2));
    array_add(faces, make_hull_face(pts, i2, i3, i0));

    // Orient each face away from the tetrahedron's center.
    center := (pts[i0] + pts[i1] + pts[i2] + pts[i3]) * 0.25;
    for *f: faces.* if dot(f.normal, center) - f.offset > 0 {
        swap(*f.b, *f.c);
        f.* = make_hull_face(pts, f.a, f.b, f.c);
    }

    corners = .[i0, i1, i2, i3];

    return corners, true;
}

// Grows the hull to take in point `pi`: the faces it sees are dropped and their horizon is joined
// to it. Points already inside change nothing.
add_hull_point :: (faces: *[..] Hull_Face, pts: [] Vec3, pi: s32, eps: float) {
    p := pts[pi];

    sees :: (f: Hull_Face, p: Vec3, eps: float) -> bool {
        return f.alive && dot(f.normal, p) - f.offset > eps;
    }

    visible := false;

    for f: faces.* if sees(f, p, eps) visible = true;
    if !visible return;

    // Horizon: directed edges of visible faces whose reverse is not on a visible face.
    horizon: [..] Poly_Edge;

    defer array_free(horizon);

    for f: faces.* {
        if !sees(f, p, eps) continue;

        edges := s32.[f.a, f.b, f.b, f.c, f.c, f.a];

        for k: 0..2 {
            u := edges[k * 2];
            v := edges[k * 2 + 1];
            shared := false;

            for g: faces.* if sees(g, p, eps) && has_edge(g, v, u) shared = true;

            if !shared array_add(*horizon, Poly_Edge.{ u, v, -1, -1 });
        }
    }

    for *f: faces.* if sees(f, p, eps) f.alive = false;
    for e: horizon array_add(faces, make_hull_face(pts, e.a, e.b, pi));
}

// Whether a triangle has the directed edge `u` to `v`.
has_edge :: (f: Hull_Face, u: s32, v: s32) -> bool {
    return (f.a == u && f.b == v) || (f.b == u && f.c == v) || (f.c == u && f.a == v);
}

// Merges the coplanar triangles of the hull into polygon faces and adds them, with their
// vertices, to `poly`.
merge_hull_faces :: (poly: *Poly, pts: [] Vec3, faces: [] Hull_Face, eps: float) {
    used := NewArray(faces.count, bool);

    defer array_free(used);

    vert_map := NewArray(pts.count, s32);

    defer array_free(vert_map);
    for *vert_map it.* = -1;

    for f, fi: faces {
        if !f.alive || used[fi] continue;

        group: [..] s32;

        defer array_free(group);

        for g, gi: faces {
            if !g.alive || used[gi] continue;

            if dot(f.normal, g.normal) > 0.99999 && abs(f.offset - g.offset) < eps * 4 {
                used[gi] = true;
                array_add(*group, cast(s32) gi);
            }
        }

        ordered := face_boundary(faces, group);

        defer array_free(ordered);

        if ordered.count < 3 continue;

        face_start := cast(s32) poly.face_index.count;

        array_add(*poly.face_normal, f.normal);
        array_add(*poly.face_offset, f.offset);
        array_add(*poly.face_start, face_start);
        array_add(*poly.face_count, cast(s32) ordered.count);

        for v: ordered {
            if vert_map[v] < 0 {
                vert_map[v] = cast(s32) poly.verts.count;
                array_add(*poly.verts, pts[v]);
            }

            array_add(*poly.face_index, vert_map[v]);
        }
    }
}

// The outline of a group of coplanar triangles, as point indices in order: the directed edges
// whose reverse is not in the group, chained. Empty when the outline has fewer than three edges.
// The caller frees the result.
face_boundary :: (faces: [] Hull_Face, group: [] s32) -> [..] s32 {
    loop_a: [..] s32;
    loop_b: [..] s32;

    defer {
        array_free(loop_a);
        array_free(loop_b);
    }

    for gi: group {
        g := faces[gi];
        edges := s32.[g.a, g.b, g.b, g.c, g.c, g.a];

        for k: 0..2 {
            u := edges[k * 2];
            v := edges[k * 2 + 1];
            interior := false;

            for hi: group if has_edge(faces[hi], v, u) interior = true;

            if !interior {
                array_add(*loop_a, u);
                array_add(*loop_b, v);
            }
        }
    }

    ordered: [..] s32;
    if loop_a.count < 3 return ordered;

    cur := loop_a[0];

    for 0..loop_a.count - 1 {
        array_add(*ordered, cur);
        next := cur;

        for e, ei: loop_a if e == cur {
            next = loop_b[ei];
            break;
        }

        cur = next;
    }

    return ordered;
}

// Builds the triangle BVH of a mesh.
build_mesh :: (mesh: *Mesh_Data, vertices: [] Vec3, indices: [] s32) {
    for v: vertices array_add(*mesh.verts, v);

    tri_count := indices.count / 3;

    ids: [..] s32;

    defer array_free(ids);
    centers: [..] Vec3;

    defer array_free(centers);

    for t: 0..tri_count - 1 {
        array_add(*ids, cast(s32) t);
        a := vertices[indices[t * 3]];
        b := vertices[indices[t * 3 + 1]];
        c := vertices[indices[t * 3 + 2]];

        array_add(*centers, (a + b + c) * (1.0 / 3.0));
    }

    array_add(*mesh.nodes, Mesh_Node.{});
    if tri_count > 0 build_mesh_node(mesh, 0, ids, centers, indices, 0, cast(s32) tri_count);

    for 0..tri_count - 1 array_add(*mesh.tri_slot, cast(s32) 0);
    for id, slot: mesh.tri_id mesh.tri_slot[id] = cast(s32) slot;
}

MESH_LEAF_SIZE :: 8;

// Builds the node `index` over `ids[first .. first + count)`, splitting at the median of the
// widest axis of the triangle centers.
build_mesh_node :: (mesh: *Mesh_Data, index: s32, ids: [] s32, centers: [] Vec3, indices: [] s32, first: s32, count: s32) {
    box: Aabb3;
    cbox: Aabb3;

    for i: first..first + count - 1 {
        t := ids[i];
        for k: 0..2 box = merge(box, mesh.verts[indices[t * 3 + k]]);
        cbox = merge(cbox, centers[t]);
    }

    mesh.nodes[index].box = box;

    if count <= MESH_LEAF_SIZE {
        mesh.nodes[index].first = cast(s32) mesh.tri_a.count;
        mesh.nodes[index].count = count;

        for i: first..first + count - 1 {
            t := ids[i];
            a := indices[t * 3];
            b := indices[t * 3 + 1];
            c := indices[t * 3 + 2];

            array_add(*mesh.tri_a, a);
            array_add(*mesh.tri_b, b);
            array_add(*mesh.tri_c, c);
            array_add(*mesh.tri_id, t);

            tb: Aabb3;
            tb = merge(tb, mesh.verts[a]);
            tb = merge(tb, mesh.verts[b]);
            tb = merge(tb, mesh.verts[c]);
            array_add(*mesh.box_min_x, tb.min.x);
            array_add(*mesh.box_min_y, tb.min.y);
            array_add(*mesh.box_min_z, tb.min.z);
            array_add(*mesh.box_max_x, tb.max.x);
            array_add(*mesh.box_max_y, tb.max.y);
            array_add(*mesh.box_max_z, tb.max.z);
        }

        return;
    }

    d := cbox.max - cbox.min;
    axis := 0;

    if d.y > d.x axis = 1;
    if d.z > d.e[axis] axis = 2;

    sort_ids_by_axis(array_view(ids, first, count), centers, axis);

    left := cast(s32) mesh.nodes.count;

    array_add(*mesh.nodes, Mesh_Node.{});
    array_add(*mesh.nodes, Mesh_Node.{});
    mesh.nodes[index].first = left;
    mesh.nodes[index].count = 0;

    half := count / 2;

    build_mesh_node(mesh, left, ids, centers, indices, first, half);
    build_mesh_node(mesh, left + 1, ids, centers, indices, first + half, count - half);
}

// Sorts triangle ids by the center coordinate on `axis` (ties by id), with a bottom-up merge sort.
sort_ids_by_axis :: (ids: [] s32, centers: [] Vec3, axis: int) {
    n := ids.count;
    scratch := NewArray(n, s32);

    defer array_free(scratch);

    src := ids;
    dst := scratch;
    width := 1;

    while width < n {
        i := 0;
        while i < n {
            mid := min(i + width, n);
            hi := min(i + 2 * width, n);
            a := i;
            b := mid;
            o := i;

            while a < mid && b < hi {
                ca := centers[src[a]].e[axis];
                cb := centers[src[b]].e[axis];

                if ca < cb || (ca == cb && src[a] <= src[b]) {
                    dst[o] = src[a];
                    a += 1;
                } else {
                    dst[o] = src[b];
                    b += 1;
                }

                o += 1;
            }

            while a < mid {
                dst[o] = src[a];
                a += 1;
                o += 1;
            }

            while b < hi {
                dst[o] = src[b];
                b += 1;
                o += 1;
            }

            i += 2 * width;
        }

        tmp := src;

        src = dst;
        dst = tmp;
        width *= 2;
    }

    if src.data != ids.data memcpy(ids.data, src.data, n * size_of(s32));
}

// The corners of triangle `id` of a mesh (the id the caller gave it) or heightfield, in shape space.
shape_triangle :: (s: *Shape, id: s32) -> Vec3, Vec3, Vec3 {
    if s.type == .HEIGHTFIELD {
        h := *s.height;
        cell := id / 2;
        ix := cell % (h.nx - 1);
        iz := cell / (h.nx - 1);
        p00 := Vec3.{ ix * h.cell, h.heights[iz * h.nx + ix], iz * h.cell };
        p10 := Vec3.{ (ix + 1) * h.cell, h.heights[iz * h.nx + ix + 1], iz * h.cell };
        p01 := Vec3.{ ix * h.cell, h.heights[(iz + 1) * h.nx + ix], (iz + 1) * h.cell };
        p11 := Vec3.{ (ix + 1) * h.cell, h.heights[(iz + 1) * h.nx + ix + 1], (iz + 1) * h.cell };

        if id & 1 == 0 return p00, p01, p10;

        return p10, p01, p11;
    }

    // Meshes are searched by BVH order; the lookup by original id goes through `mesh_triangle`.
    return mesh_triangle(s, id);
}

// The corners of the mesh triangle whose original index is `id`.
mesh_triangle :: (s: *Shape, id: s32) -> Vec3, Vec3, Vec3 {
    m := *s.mesh;
    slot := m.tri_slot[id];
    return m.verts[m.tri_a[slot]], m.verts[m.tri_b[slot]], m.verts[m.tri_c[slot]];
}

// Collects, in ascending order, the ids of the triangles of a mesh or heightfield whose boxes overlap
// `box` (shape space). `tested` counts the box tests made.
query_triangles :: (s: *Shape, box: Aabb3, out: *[..] s32, tested: *s32, counter: *s32) {
    start := out.count;

    if s.type == .HEIGHTFIELD {
        h := *s.height;
        ix0 := max(0, cast(s32) floor((box.min.x) / h.cell));
        ix1 := min(h.nx - 2, cast(s32) floor((box.max.x) / h.cell));
        iz0 := max(0, cast(s32) floor((box.min.z) / h.cell));
        iz1 := min(h.nz - 2, cast(s32) floor((box.max.z) / h.cell));

        for iz: iz0..iz1 for ix : ix0..ix1 {
            cell := iz * (h.nx - 1) + ix;
            tested.* += 2;
            push(out, cell * 2, counter);
            push(out, cell * 2 + 1, counter);
        }

        return;
    }

    m := *s.mesh;
    if m.nodes.count == 0 || m.tri_a.count == 0 return;

    stack: [64] s32;
    top := 0;

    stack[0] = 0;
    top = 1;
    hits: [MESH_LEAF_SIZE] s32;

    while top > 0 {
        top -= 1;
        node := m.nodes[stack[top]];

        tested.* += 1;
        if !overlaps(node.box, box) continue;

        if node.count == 0 {
            stack[top] = node.first;
            top += 1;
            stack[top] = node.first + 1;
            top += 1;
            continue;
        }

        // Test the leaf's triangle boxes four at a time.
        n := node.count;
        found := overlap_boxes(box,
            .{ n, m.box_min_x.data + node.first }, .{ n, m.box_min_y.data + node.first }, .{ n, m.box_min_z.data + node.first },
            .{ n, m.box_max_x.data + node.first }, .{ n, m.box_max_y.data + node.first }, .{ n, m.box_max_z.data + node.first }, hits);

        tested.* += n;

        for k: 0..found - 1 push(out, m.tri_id[node.first + hits[k]], counter);
    }

    sort_s32(.{ out.count - start, out.data + start });
}
