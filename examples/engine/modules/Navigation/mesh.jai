// The mesh as one set of polygons: joining the tiles, links between polygons, off-mesh links and
// the geometry of a single polygon.

// The height of the polygon's ground at (x, z).
//
// ```jai
// y := poly_height(mesh, 0, 1.5, 2.0);
// ```
poly_height :: (mesh: *Nav_Mesh, poly: s32, x: float, z: float) -> float {
    p := *mesh.polys[poly];
    return p.center.y + p.slope.x * (x - p.center.x) + p.slope.y * (z - p.center.z);
}

// Whether (x, z) lies over the polygon.
point_in_poly :: (mesh: *Nav_Mesh, poly: s32, x: float, z: float) -> bool {
    p := *mesh.polys[poly];

    for i: 0..p.vertex_count - 1 {
        a := mesh.vertices[p.first_vertex + i];
        b := mesh.vertices[p.first_vertex + (i + 1) % p.vertex_count];
        if (b.x - a.x) * (z - a.z) - (b.z - a.z) * (x - a.x) < -0.000001 return false;
    }

    return true;
}

// The point of the polygon's ground closest to `point` (measured on the ground plane), and
// whether `point` is over the polygon.
//
// ```jai
// q, over := closest_point_on_poly(mesh, 0, .{ 50, 3, 50 });
// ```
closest_point_on_poly :: (mesh: *Nav_Mesh, poly: s32, point: Vec3) -> Vec3, bool {
    if point_in_poly(mesh, poly, point.x, point.z) {
        return .{ point.x, poly_height(mesh, poly, point.x, point.z), point.z }, true;
    }

    p := *mesh.polys[poly];
    best := Vec2.{};
    best_d2 := FLOAT_MAX;

    for i: 0..p.vertex_count - 1 {
        a := mesh.vertices[p.first_vertex + i];
        b := mesh.vertices[p.first_vertex + (i + 1) % p.vertex_count];
        q := closest_on_segment_xz(point, a, b);
        d2 := (q.x - point.x) * (q.x - point.x) + (q.y - point.z) * (q.y - point.z);

        if d2 < best_d2 {
            best_d2 = d2;
            best = q;
        }
    }

    return .{ best.x, poly_height(mesh, poly, best.x, best.y), best.y }, false;
}

// The point (x, z) of the segment ab closest to p, measured on the ground plane.
closest_on_segment_xz :: (p: Vec3, a: Vec3, b: Vec3) -> Vec2 {
    dx := b.x - a.x;
    dz := b.z - a.z;
    length2 := dx * dx + dz * dz;
    t: float = 0;

    if length2 > 0.000000000001 t = clamp(((p.x - a.x) * dx + (p.z - a.z) * dz) / length2, 0, 1);

    return .{ a.x + dx * t, a.z + dz * t };
}

// The polygon nearest to `point` that is within `extents` (half sizes) of it and has an allowed
// area (bit `n` of `allowed` for area `n`), and the closest point of it. A polygon the point is over
// is measured by the height difference alone. Returns -1 if there is none.
//
// ```jai
// poly, at := nearest_poly(mesh, .{ 1, 0, 1 }, .{ 1, 2, 1 });
// ```
nearest_poly :: (mesh: *Nav_Mesh, point: Vec3, extents: Vec3, allowed: u32 = 0xFFFF_FFFF) -> s32, Vec3 {
    best: s32 = -1;
    best_d2 := FLOAT_MAX;
    best_point := point;

    if mesh.polys.count == 0 || mesh.lookup_width == 0 return best, best_point;

    x0, z0, x1, z1 := lookup_range(mesh, point.x - extents.x, point.z - extents.z, point.x + extents.x, point.z + extents.z);

    for z: z0..z1 for x : x0..x1 {
        cell := x + z * mesh.lookup_width;

        for k: mesh.lookup_start[cell]..mesh.lookup_start[cell + 1] - 1 {
            index := mesh.lookup_items[k];
            p := *mesh.polys[index];

            if allowed & (cast(u32) 1 << p.area) == 0 continue;
            if p.bounds.max.x < point.x - extents.x || p.bounds.min.x > point.x + extents.x continue;
            if p.bounds.max.z < point.z - extents.z || p.bounds.min.z > point.z + extents.z continue;
            if p.bounds.max.y < point.y - extents.y || p.bounds.min.y > point.y + extents.y continue;

            q, over := closest_point_on_poly(mesh, index, point);
            dy := q.y - point.y;

            if abs(dy) > extents.y continue;

            d2 := dy * dy;

            if !over {
                dx := q.x - point.x;
                dz := q.z - point.z;
                if abs(dx) > extents.x || abs(dz) > extents.z continue;
                d2 += dx * dx + dz * dz;
            }

            if d2 < best_d2 || (d2 == best_d2 && index < best) {
                best = index;
                best_d2 = d2;
                best_point = q;
            }
        }
    }

    return best, best_point;
}

// Adds an off-mesh link to the mesh and joins it to the polygons near its ends. Returns its index.
// A link whose ends find no polygon stays in the list but joins nothing (`link_valid` is false).
add_off_mesh_link :: (mesh: *Nav_Mesh, link: Nav_Off_Mesh_Link) -> s32 {
    array_add(*mesh.off_mesh_links, link);
    rebuild_links(mesh);
    mesh.version += 1;
    return cast(s32) mesh.off_mesh_links.count - 1;
}

// Removes an off-mesh link. The indices of the links after it go down by one.
remove_off_mesh_link :: (mesh: *Nav_Mesh, index: s32) {
    if index < 0 || index >= mesh.off_mesh_links.count return;

    for i: index..mesh.off_mesh_links.count - 2 mesh.off_mesh_links[i] = mesh.off_mesh_links[i + 1];

    mesh.off_mesh_links.count -= 1;
    rebuild_links(mesh);
    mesh.version += 1;
}

#scope_module

// The lookup cells that cover a box on the ground, clamped to the grid.
lookup_range :: (mesh: *Nav_Mesh, min_x: float, min_z: float, max_x: float, max_z: float) -> s32, s32, s32, s32 {
    inv := 1 / mesh.lookup_cell;
    x0 := clamp(cast(s32) floor((min_x - mesh.bounds.min.x) * inv), 0, mesh.lookup_width - 1);
    z0 := clamp(cast(s32) floor((min_z - mesh.bounds.min.z) * inv), 0, mesh.lookup_depth - 1);
    x1 := clamp(cast(s32) floor((max_x - mesh.bounds.min.x) * inv), 0, mesh.lookup_width - 1);
    z1 := clamp(cast(s32) floor((max_z - mesh.bounds.min.z) * inv), 0, mesh.lookup_depth - 1);

    return x0, z0, x1, z1;
}

// Joins the tiles into the mesh's polygons, finds their neighbors and builds the lookup grid.
assemble :: (mesh: *Nav_Mesh) {
    mesh.polys.count = 0;
    mesh.vertices.count = 0;
    mesh.bounds = .{};

    for *tile: mesh.tiles {
        base := cast(s32) mesh.vertices.count;

        for poly: tile.polys {
            copy := poly;
            copy.first_vertex += base;
            array_add(*mesh.polys, copy);
            mesh.bounds = merge(mesh.bounds, poly.bounds);
        }

        for v: tile.vertices array_add(*mesh.vertices, v);
    }

    build_lookup(mesh);
    rebuild_links(mesh);
    mesh.version += 1;
}

// Builds the grid that finds polygons by position.
build_lookup :: (mesh: *Nav_Mesh) {
    mesh.lookup_width = 0;
    mesh.lookup_depth = 0;
    mesh.lookup_start.count = 0;
    mesh.lookup_items.count = 0;
    if mesh.polys.count == 0 return;

    mesh.lookup_cell = max(mesh.settings.cell_size * 8, 2);
    mesh.lookup_width = max(1, cast(s32) ceil((mesh.bounds.max.x - mesh.bounds.min.x) / mesh.lookup_cell));
    mesh.lookup_depth = max(1, cast(s32) ceil((mesh.bounds.max.z - mesh.bounds.min.z) / mesh.lookup_cell));
    cells := mesh.lookup_width * mesh.lookup_depth;

    array_resize(*mesh.lookup_start, cells + 1);
    for i: 0..cells mesh.lookup_start[i] = 0;

    // Count the polygons per cell, turn the counts into starts, then place the polygons: the
    // items of a cell are in polygon order.
    for *p: mesh.polys {
        x0, z0, x1, z1 := lookup_range(mesh, p.bounds.min.x, p.bounds.min.z, p.bounds.max.x, p.bounds.max.z);
        for z: z0..z1 for x : x0..x1 mesh.lookup_start[x + z * mesh.lookup_width] += 1;
    }

    sum: s32 = 0;

    for i: 0..cells {
        count := mesh.lookup_start[i];
        mesh.lookup_start[i] = sum;
        sum += count;
    }

    array_resize(*mesh.lookup_items, sum);
    cursor: [..] s32;

    defer array_free(cursor);
    for i: 0..cells - 1 array_add(*cursor, mesh.lookup_start[i]);

    for *p, index: mesh.polys {
        x0, z0, x1, z1 := lookup_range(mesh, p.bounds.min.x, p.bounds.min.z, p.bounds.max.x, p.bounds.max.z);

        for z: z0..z1 for x : x0..x1 {
            cell := x + z * mesh.lookup_width;
            mesh.lookup_items[cursor[cell]] = cast(s32) index;
            cursor[cell] += 1;
        }
    }
}

// Rebuilds every link: shared edges between polygons, then the off-mesh links.
rebuild_links :: (mesh: *Nav_Mesh) {
    mesh.links.count = 0;
    array_resize(*mesh.link_valid, mesh.off_mesh_links.count);
    for i: 0..mesh.off_mesh_links.count - 1 mesh.link_valid[i] = false;

    count := mesh.polys.count;
    if count == 0 return;

    // Edge links, polygon by polygon.
    edge_links: [..] Nav_Connection;
    edge_first: [..] s32;
    edge_count: [..] s32;
    stamp: [..] u32;

    defer {
        array_free(edge_links);
        array_free(edge_first);
        array_free(edge_count);
        array_free(stamp);
    }

    array_resize(*edge_first, count);
    array_resize(*edge_count, count);
    array_resize(*stamp, count);

    climb := mesh.settings.max_climb + mesh.settings.cell_height * 2;
    cs := mesh.settings.cell_size;
    ox := mesh.origin.x;
    oz := mesh.origin.z;

    for *p, loop_index: mesh.polys {
        index := cast(s32) loop_index;
        edge_first[index] = cast(s32) edge_links.count;
        x0 := p.cells[0];
        z0 := p.cells[1];
        x1 := p.cells[2];
        z1 := p.cells[3];

        cx0, cz0, cx1, cz1 := lookup_range(mesh, p.bounds.min.x - cs, p.bounds.min.z - cs, p.bounds.max.x + cs, p.bounds.max.z + cs);

        for edge: 0..3 {
            tag := cast(u32) (index * 4 + cast(s32) edge + 1);

            for cz: cz0..cz1 for cx : cx0..cx1 {
                cell := cx + cz * mesh.lookup_width;

                for k: mesh.lookup_start[cell]..mesh.lookup_start[cell + 1] - 1 {
                    other := mesh.lookup_items[k];
                    if other == index || stamp[other] == tag continue;

                    q := *mesh.polys[other];

                    // Does `q` touch this edge, and over which cells (lo..hi)?
                    lo: s32;
                    hi: s32;
                    touches := false;

                    if edge == 0 && q.cells[3] == z0 - 1 {
                        lo = max(x0, q.cells[0]);
                        hi = min(x1, q.cells[2]);
                        touches = lo <= hi;
                    } else if edge == 1 && q.cells[0] == x1 + 1 {
                        lo = max(z0, q.cells[1]);
                        hi = min(z1, q.cells[3]);
                        touches = lo <= hi;
                    } else if edge == 2 && q.cells[1] == z1 + 1 {
                        lo = max(x0, q.cells[0]);
                        hi = min(x1, q.cells[2]);
                        touches = lo <= hi;
                    } else if edge == 3 && q.cells[2] == x0 - 1 {
                        lo = max(z0, q.cells[1]);
                        hi = min(z1, q.cells[3]);
                        touches = lo <= hi;
                    }

                    if !touches continue;

                    // The shared part of the edge: `right` nearer the edge's start, `left` its end.
                    right: Vec2;
                    left: Vec2;

                    if edge == 0 {
                        right = .{ ox + cast(float) lo * cs, oz + cast(float) z0 * cs };
                        left = .{ ox + cast(float) (hi + 1) * cs, oz + cast(float) z0 * cs };
                    } else if edge == 1 {
                        right = .{ ox + cast(float) (x1 + 1) * cs, oz + cast(float) lo * cs };
                        left = .{ ox + cast(float) (x1 + 1) * cs, oz + cast(float) (hi + 1) * cs };
                    } else if edge == 2 {
                        right = .{ ox + cast(float) (hi + 1) * cs, oz + cast(float) (z1 + 1) * cs };
                        left = .{ ox + cast(float) lo * cs, oz + cast(float) (z1 + 1) * cs };
                    } else {
                        right = .{ ox + cast(float) x0 * cs, oz + cast(float) (hi + 1) * cs };
                        left = .{ ox + cast(float) x0 * cs, oz + cast(float) lo * cs };
                    }

                    // Ground at different heights (a bridge over a road) is not a neighbor.
                    ry_here := poly_height(mesh, index, right.x, right.y);
                    ry_there := poly_height(mesh, other, right.x, right.y);
                    ly_here := poly_height(mesh, index, left.x, left.y);
                    ly_there := poly_height(mesh, other, left.x, left.y);

                    stamp[other] = tag;
                    if abs(ry_here - ry_there) > climb || abs(ly_here - ly_there) > climb continue;

                    array_add(*edge_links, .{
                        to = other,
                        kind = .EDGE,
                        edge = cast(s32) edge,
                        a = .{ left.x, ly_here, left.y },
                        b = .{ right.x, ry_here, right.y },
                        off_mesh = -1,
                        area = p.area,
                    });
                }
            }
        }

        edge_count[index] = cast(s32) edge_links.count - edge_first[index];
    }

    // Off-mesh links join the polygons near their ends.
    Off :: struct {
        from: s32;
        link: Nav_Connection;
    }

    offs: [..] Off;

    defer array_free(offs);

    for *link, li: mesh.off_mesh_links {
        extents := Vec3.{ link.radius, mesh.settings.agent_height, link.radius };
        from, from_point := nearest_poly(mesh, link.start, extents);
        to, to_point := nearest_poly(mesh, link.end, extents);

        if from < 0 || to < 0 continue;

        mesh.link_valid[li] = true;
        array_add(*offs, .{ from, .{ to = to, kind = .OFF_MESH, edge = -1, a = from_point, b = to_point, off_mesh = cast(s32) li, area = link.area } });

        if link.bidirectional {
            array_add(*offs, .{ to, .{ to = from, kind = .OFF_MESH, edge = -1, a = to_point, b = from_point, off_mesh = cast(s32) li, area = link.area } });
        }
    }

    // One run of links per polygon: its edge links, then its off-mesh links.
    for *p, loop_index: mesh.polys {
        index := cast(s32) loop_index;

        p.first_link = cast(s32) mesh.links.count;

        for k: 0..edge_count[index] - 1 array_add(*mesh.links, edge_links[edge_first[index] + k]);
        for off: offs if off.from == index array_add(*mesh.links, off.link);

        p.link_count = cast(s32) mesh.links.count - p.first_link;
    }
}
