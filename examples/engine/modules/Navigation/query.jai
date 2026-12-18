// Path queries: A* over polygons, with costs per area and off-mesh links.

// What one polygon knew about the search.
Search_Node :: struct {
    position: Vec3; // where the path enters the polygon
    cost: float; // from the start
    total: float; // cost plus the estimate to the goal
    parent: s32;
    parent_link: s32;
    stamp: u32; // the search that last touched it
    closed: bool;
}

// An entry of the open list.
Open_Entry :: struct {
    total: float;
    poly: s32;
}

// The working storage of path queries on one mesh. Make one with `create_query`, free it with
// `close`. Queries after the first allocate nothing, and none may run at the same time on one query.
Nav_Query :: struct {
    mesh: *Nav_Mesh;
    nodes: [..] Search_Node;
    open: [..] Open_Entry;
    stamp: u32;
    corridor: [..] s32; // scratch for straight paths
    portals: [..] s32;
    expanded: s64; // polygons expanded by the last search, for tests and profiling
}

// Makes a query for a mesh. The query remembers the mesh, so the mesh must outlive it; after a
// rebake it adapts by itself.
create_query :: (mesh: *Nav_Mesh) -> *Nav_Query {
    query := New(Nav_Query);
    query.mesh = mesh;
    return query;
}

// Frees a query.
close :: (query: *Nav_Query) {
    array_free(query.nodes);
    array_free(query.open);
    array_free(query.corridor);
    array_free(query.portals);
    free(query);
}

// The cost of crossing ground of an area, or 0 if it may not be entered.
area_cost :: inline (filter: *Nav_Filter, area: u8) -> float {
    if filter.allowed & (cast(u32) 1 << area) == 0 return 0;
    return filter.cost[area];
}

// Finds the cheapest chain of polygons from `start_poly` to `end_poly` (A*). `start` and `end`
// are points on them. When the end cannot be reached the path leads to the polygon that came
// closest and the status is PARTIAL. `out` is cleared first.
//
// ```jai
// path: Nav_Path;
// defer free(*path);
// find_path(query, 0, 5, .{ 1, 0, 1 }, .{ 9, 0, 9 }, *filter, *path);
// ```
find_path :: (query: *Nav_Query, start_poly: s32, end_poly: s32, start: Vec3, end: Vec3, filter: *Nav_Filter, out: *Nav_Path) {
    mesh := query.mesh;

    out.polys.count = 0;
    out.links.count = 0;
    out.status = .FAILED;
    query.expanded = 0;

    if start_poly < 0 || end_poly < 0 || start_poly >= mesh.polys.count || end_poly >= mesh.polys.count return;

    if start_poly == end_poly {
        array_add(*out.polys, start_poly);
        out.status = .COMPLETE;
        return;
    }

    if query.nodes.count < mesh.polys.count array_resize(*query.nodes, mesh.polys.count);

    query.open.count = 0;
    query.stamp += 1;
    if query.stamp == 0 {
        for *node: query.nodes node.stamp = 0;
        query.stamp = 1;
    }

    // The cheapest ground sets how far the goal is thought to be, so that the estimate never
    // overshoots.
    cheapest: float = FLOAT_MAX;

    for a: 1..NAV_MAX_AREAS - 1 {
        c := area_cost(filter, cast(u8) a);
        if c > 0 cheapest = min(cheapest, c);
    }

    if cheapest == FLOAT_MAX cheapest = 1;

    estimate := cheapest * 0.999;

    start_node := *query.nodes[start_poly];
    start_node.* = .{ position = start, cost = 0, total = distance(start, end) * estimate, parent = -1, parent_link = -1, stamp = query.stamp };
    push_open(query, start_node.total, start_poly);

    best := start_poly;
    best_estimate := start_node.total;
    found := false;

    while query.open.count > 0 {
        entry := pop_open(query);
        node := *query.nodes[entry.poly];

        if node.closed || entry.total > node.total continue;

        node.closed = true;
        query.expanded += 1;

        if entry.poly == end_poly {
            found = true;
            break;
        }

        poly := *mesh.polys[entry.poly];
        here_cost := area_cost(filter, poly.area);

        if here_cost <= 0 here_cost = 1;

        for link_index: poly.first_link..poly.first_link + poly.link_count - 1 {
            link := *mesh.links[link_index];
            neighbor_poly := *mesh.polys[link.to];

            if area_cost(filter, neighbor_poly.area) <= 0 continue;

            other := *query.nodes[link.to];
            if other.stamp == query.stamp && other.closed continue;

            position: Vec3;
            step: float;

            if link.kind == .EDGE {
                position = best_crossing(node.position, end, link.a, link.b);
                step = distance(node.position, position) * here_cost;
            } else {
                link_cost := area_cost(filter, link.area);
                if link_cost <= 0 continue;
                position = link.b;
                step = distance(node.position, link.a) * here_cost + distance(link.a, link.b) * link_cost;
            }

            total_cost := node.cost + step;
            estimate_left: float;

            if link.to == end_poly {
                end_cost := area_cost(filter, neighbor_poly.area);
                total_cost += distance(position, end) * end_cost;
                position = end;
                estimate_left = 0;
            } else {
                estimate_left = distance(position, end) * estimate;
            }

            if other.stamp == query.stamp && total_cost >= other.cost continue;

            other.* = .{ position = position, cost = total_cost, total = total_cost + estimate_left,
                         parent = entry.poly, parent_link = link_index, stamp = query.stamp };
            push_open(query, other.total, link.to);

            if estimate_left < best_estimate {
                best_estimate = estimate_left;
                best = link.to;
            }
        }
    }

    last := ifx found then end_poly else best;

    // Walk back from the last polygon, then turn the path around.
    index := last;

    while index >= 0 {
        array_add(*out.polys, index);
        node := *query.nodes[index];
        if node.parent_link >= 0 array_add(*out.links, node.parent_link);
        index = node.parent;
    }

    reverse_array(out.polys);
    reverse_array(out.links);
    out.status = ifx found then Nav_Path_Status.COMPLETE else .PARTIAL;
}

// Finds a path between two points: the nearest polygons are looked up within `extents`, the polygon
// path is found and pulled tight. Writes the points to `out` (cleared first) and returns the status.
//
// ```jai
// points: [..] Vec3;
// defer array_free(points);
// status := find_path_points(query, .{ 1, 0, 1 }, .{ 9, 0, 9 }, .{}, *points);
// ```
find_path_points :: (query: *Nav_Query, start: Vec3, end: Vec3, filter: Nav_Filter, out: *[..] Vec3,
                     extents := Vec3.{ 2, 4, 2 }) -> Nav_Path_Status {
    out.count = 0;
    mesh := query.mesh;

    start_poly, start_point := nearest_poly(mesh, start, extents, filter.allowed);
    end_poly, end_point := nearest_poly(mesh, end, extents, filter.allowed);

    if start_poly < 0 || end_poly < 0 return .FAILED;

    path: Nav_Path;

    defer free(*path);
    f := filter;

    find_path(query, start_poly, end_poly, start_point, end_point, *f, *path);
    if path.status == .FAILED return .FAILED;

    points: [..] Nav_Path_Point;

    defer array_free(points);
    find_straight_path(query, path, start_point, end_point, *points, 0x7FFF_FFFF);
    shorten_path(query, path, *points, *f);
    for points array_add(out, it.position);

    return path.status;
}

// A random point on the mesh, with the polygon it is on. Polygons are picked in proportion to their
// ground area, among those the filter allows. `ok` is false if there are none. The same generator
// state gives the same point.
//
// ```jai
// rng := Prng.{ state = 7 };
// p, poly, ok := random_point(query, *rng, *filter);
// ```
random_point :: (query: *Nav_Query, rng: *Prng, filter: *Nav_Filter) -> Vec3, s32, bool {
    mesh := query.mesh;

    total: float = 0;

    for *p, index: mesh.polys if area_cost(filter, p.area) > 0 total += poly_ground_area(mesh, cast(s32) index);
    if total <= 0 return .{}, -1, false;

    pick := next_float(rng) * total;
    chosen: s32 = -1;

    for *p, index: mesh.polys {
        if area_cost(filter, p.area) <= 0 continue;
        chosen = cast(s32) index;
        pick -= poly_ground_area(mesh, chosen);
        if pick < 0 break;
    }

    p := *mesh.polys[chosen];

    // Pick a triangle of the fan in proportion to its area, then a point in it.
    v0 := mesh.vertices[p.first_vertex];
    fan_total: float = 0;

    for i: 1..p.vertex_count - 2 {
        fan_total += triangle_area_xz(v0, mesh.vertices[p.first_vertex + i], mesh.vertices[p.first_vertex + i + 1]);
    }

    pick_tri := next_float(rng) * fan_total;
    tri: s32 = 1;

    for i: 1..p.vertex_count - 2 {
        tri = cast(s32) i;
        pick_tri -= triangle_area_xz(v0, mesh.vertices[p.first_vertex + i], mesh.vertices[p.first_vertex + i + 1]);
        if pick_tri < 0 break;
    }

    a := v0;
    b := mesh.vertices[p.first_vertex + tri];
    c := mesh.vertices[p.first_vertex + tri + 1];
    s := sqrt(next_float(rng));
    t := next_float(rng);
    x := a.x * (1 - s) + b.x * (s * (1 - t)) + c.x * (s * t);
    z := a.z * (1 - s) + b.z * (s * (1 - t)) + c.z * (s * t);

    return .{ x, poly_height(mesh, chosen, x, z), z }, chosen, true;
}

// A random point within `radius` of `center` on the ground the filter allows: points around the
// center are tried until one lies on the mesh near enough. `ok` is false if none did.
random_point_around :: (query: *Nav_Query, rng: *Prng, center: Vec3, radius: float, filter: *Nav_Filter) -> Vec3, s32, bool {
    mesh := query.mesh;
    extents := Vec3.{ radius * 0.5, 4, radius * 0.5 };

    for 1..16 {
        r := radius * sqrt(next_float(rng));
        s, c := dsincos(next_float(rng) * TAU);
        candidate := Vec3.{ center.x + c * r, center.y, center.z + s * r };

        poly, point := nearest_poly(mesh, candidate, extents, filter.allowed);

        if poly < 0 continue;

        dx := point.x - center.x;
        dz := point.z - center.z;

        if dx * dx + dz * dz <= radius * radius return point, poly, true;
    }

    return .{}, -1, false;
}

#scope_module

// The ground area of a polygon on the xz plane.
poly_ground_area :: (mesh: *Nav_Mesh, poly: s32) -> float {
    p := *mesh.polys[poly];
    v0 := mesh.vertices[p.first_vertex];
    total: float = 0;

    for i: 1..p.vertex_count - 2 total += triangle_area_xz(v0, mesh.vertices[p.first_vertex + i], mesh.vertices[p.first_vertex + i + 1]);

    return total;
}

// The area of a triangle seen from above.
triangle_area_xz :: inline (a: Vec3, b: Vec3, c: Vec3) -> float {
    return abs((b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x)) * 0.5;
}

// The distance between two points.
distance :: inline (a: Vec3, b: Vec3) -> float {
    d := b - a;
    return sqrt(d.x * d.x + d.y * d.y + d.z * d.z);
}

// Turns an array around.
reverse_array :: (items: [..] $T) {
    i := 0;
    j := items.count - 1;

    while i < j {
        t := items[i];

        items[i] = items[j];
        items[j] = t;
        i += 1;
        j -= 1;
    }
}

// Adds a polygon to the open list (a binary heap, smallest total first, ties by polygon).
push_open :: (query: *Nav_Query, total: float, poly: s32) {
    array_add(*query.open, .{ total, poly });
    i := query.open.count - 1;

    while i > 0 {
        parent := (i - 1) / 2;
        if !entry_less(query.open[i], query.open[parent]) break;

        t := query.open[i];

        query.open[i] = query.open[parent];
        query.open[parent] = t;
        i = parent;
    }
}

// Removes and returns the smallest entry of the open list.
pop_open :: (query: *Nav_Query) -> Open_Entry {
    top := query.open[0];
    last := query.open[query.open.count - 1];

    query.open.count -= 1;

    if query.open.count > 0 {
        query.open[0] = last;
        i := 0;

        while true {
            l := i * 2 + 1;
            r := l + 1;
            smallest := i;

            if l < query.open.count && entry_less(query.open[l], query.open[smallest]) smallest = l;
            if r < query.open.count && entry_less(query.open[r], query.open[smallest]) smallest = r;
            if smallest == i break;

            t := query.open[i];

            query.open[i] = query.open[smallest];
            query.open[smallest] = t;
            i = smallest;
        }
    }

    return top;
}

// Whether open entry `a` comes before `b`.
entry_less :: inline (a: Open_Entry, b: Open_Entry) -> bool {
    if a.total != b.total return a.total < b.total;
    return a.poly < b.poly;
}

// The point of the segment ab that a walk from `from` to `to` through it passes (the shortest such
// walk, on the ground plane): where the straight line crosses, or the end that costs least.
best_crossing :: (from: Vec3, to: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    ex := b.x - a.x;
    ez := b.z - a.z;
    length := sqrt(ex * ex + ez * ez);

    if length < 0.000001 return a;

    // The segment's unit normal and how far each point is from its line.
    nx := -ez / length;
    nz := ex / length;
    side_from := (from.x - a.x) * nx + (from.z - a.z) * nz;
    side_to := (to.x - a.x) * nx + (to.z - a.z) * nz;

    // On the same side: mirror the goal, so that the walk crosses the line.
    mirrored_x := to.x;
    mirrored_z := to.z;
    mirrored_side := side_to;

    if side_from * side_to > 0 {
        mirrored_x = to.x - 2 * side_to * nx;
        mirrored_z = to.z - 2 * side_to * nz;
        mirrored_side = -side_to;
    }

    u: float = 0.5;
    span := side_from - mirrored_side;

    if abs(span) > 0.000001 {
        t := side_from / span;
        hx := from.x + (mirrored_x - from.x) * t;
        hz := from.z + (mirrored_z - from.z) * t;
        u = clamp(((hx - a.x) * ex + (hz - a.z) * ez) / (length * length), 0, 1);
    }

    return a + (b - a) * u;
}

// Cuts corners of a straight path that the corridor forced but the mesh does not: a point is
// dropped when the walk from the one before it to a later one stays on the mesh and costs no more
// than the way round. Points that start or end an off-mesh crossing are kept.
shorten_path :: (query: *Nav_Query, path: Nav_Path, points: *[..] Nav_Path_Point, filter: *Nav_Filter) {
    count := points.count;
    if count < 3 return;

    kept := 1;
    i := 0;

    while i < count - 1 {
        // The farthest point that can be walked to straight from point i, without passing a crossing.
        limit := i + 1;
        while limit < count - 1 && !(points.*[limit].flags & (.OFF_MESH_START | .OFF_MESH_END)) limit += 1;

        from := points.*[i];
        next := i + 1;
        j := limit;

        while j > i + 1 {
            direct := surface_raycast(query, path.polys[from.index], from.position, points.*[j].position, filter);

            if !direct.hit {
                // What the way through the corners costs.
                around: float = 0;

                for k: i..j - 1 {
                    leg := surface_raycast(query, path.polys[points.*[k].index], points.*[k].position, points.*[k + 1].position, filter);
                    around += ifx leg.hit then distance(points.*[k].position, points.*[k + 1].position) else leg.cost;
                }

                if direct.cost <= around * 1.0001 {
                    next = j;
                    break;
                }
            }

            j -= 1;
        }

        points.*[kept] = points.*[next];
        kept += 1;
        i = next;
    }

    points.count = kept;
}
