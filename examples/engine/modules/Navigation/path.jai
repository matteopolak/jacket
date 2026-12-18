// Pulling paths tight, rays along the surface and constrained movement.

// Pulls a chain of polygons tight into the straight path through it (the funnel algorithm): the
// points where it has to bend, between the clamped `start` and `end`. Off-mesh links give a pair of
// points (`OFF_MESH_START`, `OFF_MESH_END`). At most `max_points` are written. `out` is cleared first.
//
// ```jai
// points: [..] Nav_Path_Point;
// defer array_free(points);
// find_straight_path(query, path, start, end, *points, 64);
// ```
find_straight_path :: (query: *Nav_Query, path: Nav_Path, start: Vec3, end: Vec3, out: *[..] Nav_Path_Point, max_points: s32) {
    out.count = 0;
    mesh := query.mesh;

    if path.polys.count == 0 || max_points <= 0 return;

    last := cast(s32) path.polys.count - 1;
    first_point, _ := closest_point_on_poly(mesh, path.polys[0], start);
    last_point, _2 := closest_point_on_poly(mesh, path.polys[last], end);

    add_path_point(out, first_point, .START, 0, -1);

    segment_start: s32 = 0;
    segment_point := first_point;

    for i: 0..last - 1 {
        link_index := path.links[i];
        link := *mesh.links[link_index];

        if link.kind != .OFF_MESH continue;

        // The straight path ends where the agent leaves the ground and starts again where it lands.
        if !funnel(mesh, path, segment_start, cast(s32) i, segment_point, link.a, out, .OFF_MESH_START, max_points, link_index) return;

        add_path_point(out, link.b, .OFF_MESH_END, cast(s32) i + 1, link_index);
        segment_start = cast(s32) i + 1;
        segment_point = link.b;
    }

    funnel(mesh, path, segment_start, last, segment_point, last_point, out, .END, max_points, -1);
}

// Runs the funnel over the portals between `path.polys[first]` and `path.polys[last]`. Returns
// false if `out` is full.
funnel :: (mesh: *Nav_Mesh, path: Nav_Path, first: s32, last: s32, start: Vec3, end: Vec3, out: *[..] Nav_Path_Point,
           end_flags: Nav_Point_Flags, max_points: s32, end_link: s32) -> bool {
    count := last - first;

    apex := start;
    left := start;
    right := start;
    apex_index: s32 = 0;
    left_index: s32 = 0;
    right_index: s32 = 0;

    i: s32 = 0;

    while i <= count {
        new_left: Vec3;
        new_right: Vec3;

        if i < count {
            link := *mesh.links[path.links[first + i]];
            new_left = link.a;
            new_right = link.b;
        } else {
            new_left = end;
            new_right = end;
        }

        // Tighten the right side.
        if triangle_side(apex, right, new_right) >= 0 {
            if same_point(apex, right) || triangle_side(apex, left, new_right) < 0 {
                right = new_right;
                right_index = i;
            } else {
                // The right side crossed the left: the left point becomes a corner.
                if out.count >= max_points return false;

                add_path_point(out, left, 0, first + left_index + 1, -1);
                apex = left;
                apex_index = left_index;
                left = apex;
                right = apex;
                left_index = apex_index;
                right_index = apex_index;
                i = apex_index + 1;
                continue;
            }
        }

        // Tighten the left side.
        if triangle_side(apex, left, new_left) <= 0 {
            if same_point(apex, left) || triangle_side(apex, right, new_left) > 0 {
                left = new_left;
                left_index = i;
            } else {
                if out.count >= max_points return false;

                add_path_point(out, right, 0, first + right_index + 1, -1);
                apex = right;
                apex_index = right_index;
                left = apex;
                right = apex;
                left_index = apex_index;
                right_index = apex_index;
                i = apex_index + 1;
                continue;
            }
        }

        i += 1;
    }

    if out.count >= max_points return false;

    add_path_point(out, end, end_flags, last, end_link);

    return true;
}

// Twice the signed area of the triangle abc on the ground plane: positive when c is to the left of
// the line from a to b.
triangle_side :: inline (a: Vec3, b: Vec3, c: Vec3) -> float {
    return (b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x);
}

// Whether two points are the same on the ground plane, give or take a sixteenth of a millimeter.
same_point :: inline (a: Vec3, b: Vec3) -> bool {
    dx := a.x - b.x;
    dz := a.z - b.z;
    return dx * dx + dz * dz < 0.000000004;
}

// Appends a point to a straight path, or merges it into the last one when they are at the same place.
add_path_point :: (out: *[..] Nav_Path_Point, position: Vec3, flags: Nav_Point_Flags, index: s32, link: s32) {
    if out.count > 0 && same_point(out.*[out.count - 1].position, position) && !(flags & .OFF_MESH_END) {
        // The same place twice (a corner at the end, say): one point with both meanings.
        last := *out.*[out.count - 1];
        last.flags |= flags;

        if flags != 0 {
            last.index = index;
            if link >= 0 last.link = link;
        }

        return;
    }

    array_add(out, .{ position = position, flags = flags, index = index, link = link });
}

// Walks a ray over the surface from `start` toward `end` (measured on the ground plane), crossing
// from polygon to polygon through shared edges the filter allows, until it reaches `end` or the
// edge of the mesh. Heights come from the polygons the ray crosses. `start_poly` must be the polygon
// `start` is over.
//
// ```jai
// hit := surface_raycast(query, poly, .{ 1, 0, 1 }, .{ 9, 0, 1 }, *filter);
// if hit.hit print("a wall at %\n", hit.point);
// ```
surface_raycast :: (query: *Nav_Query, start_poly: s32, start: Vec3, end: Vec3, filter: *Nav_Filter) -> Nav_Ray_Hit {
    mesh := query.mesh;
    result := Nav_Ray_Hit.{ t = 1, poly = start_poly, point = end };

    if start_poly < 0 || start_poly >= mesh.polys.count return result;

    current := start_poly;
    dx := end.x - start.x;
    dz := end.z - start.z;
    length := sqrt(dx * dx + dz * dz);
    entered: float = 0;

    for 0..255 {
        overlaps, t_min, t_max, exit_edge := clip_segment(mesh, current, start, dx, dz);

        _ = t_min;

        if !overlaps {
            // The start is not over the polygon at all (it is only just outside).
            result.hit = true;
            result.t = 0;
            result.point = start;
            result.poly = current;

            return result;
        }

        here := area_cost(filter, mesh.polys[current].area);
        if here <= 0 here = 1;

        if exit_edge < 0 || t_max >= 1 {
            result.cost += max(1 - entered, 0) * length * here;
            result.poly = current;
            result.point = .{ end.x, poly_height(mesh, current, end.x, end.z), end.z };
            return result;
        }

        t_max = max(t_max, 0);
        result.cost += max(t_max - entered, 0) * length * here;
        entered = max(entered, t_max);
        px := start.x + dx * t_max;
        pz := start.z + dz * t_max;

        // Across the edge: the neighbor whose shared part holds the exit point.
        poly := *mesh.polys[current];
        next: s32 = -1;

        for k: poly.first_link..poly.first_link + poly.link_count - 1 {
            link := *mesh.links[k];
            if link.kind != .EDGE || link.edge != exit_edge continue;
            if area_cost(filter, mesh.polys[link.to].area) <= 0 continue;
            if !portal_holds(mesh, current, link, px, pz) continue;

            next = link.to;
            break;
        }

        if next >= 0 {
            current = next;
            continue;
        }

        a := mesh.vertices[poly.first_vertex + exit_edge];
        b := mesh.vertices[poly.first_vertex + (exit_edge + 1) % poly.vertex_count];
        nx := b.z - a.z;
        nz := a.x - b.x;
        l := sqrt(nx * nx + nz * nz);

        result.hit = true;
        result.t = t_max;
        result.poly = current;
        result.point = .{ px, poly_height(mesh, current, px, pz), pz };
        if l > 0 result.normal = .{ nx / l, 0, nz / l };

        return result;
    }

    result.poly = current;

    return result;
}

// Whether the point (x, z) on the edge of `poly` lies within the part of it that `link` shares.
portal_holds :: (mesh: *Nav_Mesh, poly: s32, link: *Nav_Connection, x: float, z: float) -> bool {
    p := *mesh.polys[poly];
    v0 := mesh.vertices[p.first_vertex + link.edge];
    v1 := mesh.vertices[p.first_vertex + (link.edge + 1) % p.vertex_count];
    ex := v1.x - v0.x;
    ez := v1.z - v0.z;
    length2 := ex * ex + ez * ez;

    if length2 <= 0 return false;

    t := ((x - v0.x) * ex + (z - v0.z) * ez) / length2;
    ta := ((link.a.x - v0.x) * ex + (link.a.z - v0.z) * ez) / length2;
    tb := ((link.b.x - v0.x) * ex + (link.b.z - v0.z) * ez) / length2;
    slack := 0.0005;

    return t >= min(ta, tb) - slack && t <= max(ta, tb) + slack;
}

// Clips the segment from `s` along (dx, dz) to the polygon: whether any of it is inside, where it
// enters and leaves (0 to 1 along the segment) and by which edge it leaves (-1 if it stays).
clip_segment :: (mesh: *Nav_Mesh, poly: s32, s: Vec3, dx: float, dz: float) -> bool, float, float, s32 {
    p := *mesh.polys[poly];
    t_min: float = 0;
    t_max: float = 1;
    exit_edge: s32 = -1;

    for i: 0..p.vertex_count - 1 {
        a := mesh.vertices[p.first_vertex + i];
        b := mesh.vertices[p.first_vertex + (i + 1) % p.vertex_count];
        ex := b.x - a.x;
        ez := b.z - a.z;

        // Inside is left of the edge: n0 + t * k >= 0.
        n0 := ex * (s.z - a.z) - ez * (s.x - a.x);
        k := ex * dz - ez * dx;

        if abs(k) < 0.000001 {
            if n0 < -0.00001 return false, 0, 0, -1;
            continue;
        }

        t := -n0 / k;

        if k < 0 {
            if t < t_max {
                t_max = t;
                exit_edge = cast(s32) i;
            }
        } else {
            if t > t_min t_min = t;
        }

        if t_min > t_max return false, 0, 0, -1;
    }

    return true, t_min, t_max, exit_edge;
}

// Moves a point over the surface toward `target`, sliding along the edges of the mesh instead of
// leaving it. `poly` is the polygon `start` is on. Returns where the point ends up and the polygon
// it is on; heights come from the ground. Allocates nothing.
//
// ```jai
// position, poly = move_on_surface(query, poly, position, position + step, *filter);
// ```
move_on_surface :: (query: *Nav_Query, poly: s32, start: Vec3, target: Vec3, filter: *Nav_Filter) -> Vec3, s32 {
    mesh := query.mesh;
    if poly < 0 || poly >= mesh.polys.count return start, poly;

    position, _ := closest_point_on_poly(mesh, poly, start);
    current := poly;
    goal := target;

    for 0..3 {
        hit := surface_raycast(query, current, position, goal, filter);

        current = hit.poly;

        if !hit.hit {
            position = .{ goal.x, poly_height(mesh, current, goal.x, goal.z), goal.z };
            break;
        }

        // Stop just inside the edge and slide along it with what is left of the move.
        position = .{ hit.point.x - hit.normal.x * 0.0005, hit.point.y, hit.point.z - hit.normal.z * 0.0005 };
        rx := goal.x - hit.point.x;
        rz := goal.z - hit.point.z;
        into := rx * hit.normal.x + rz * hit.normal.z;

        if into > 0 {
            rx -= hit.normal.x * into;
            rz -= hit.normal.z * into;
        }

        if rx * rx + rz * rz < 0.00000001 break;

        goal = .{ position.x + rx, goal.y, position.z + rz };
    }

    // The slide may end on a corner just outside; make sure the point is over the polygon.
    position, _ = closest_point_on_poly(mesh, current, position);

    return position, current;
}
