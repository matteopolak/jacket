// Making and updating meshes: the public bake procedures.

// Bakes a navigation mesh from triangles. `settings.tile_size` splits the grid into square tiles
// that can later be baked again with `rebake_navmesh`. An input with no triangles gives an empty
// mesh. Free the result with `close`.
//
// ```jai
// vertices := Vec3.[.{ 0, 0, 0 }, .{ 4, 0, 0 }, .{ 4, 0, 4 }, .{ 0, 0, 4 }];
// indices := s32.[0, 2, 1, 0, 3, 2];
// mesh := bake_navmesh(.{ vertices = vertices, indices = indices }, .{});
// defer close(mesh);
// assert(mesh.polys.count > 0);
// ```
bake_navmesh :: (input: Nav_Input, settings := Nav_Build_Settings.{}) -> *Nav_Mesh {
    mesh := New(Nav_Mesh);
    mesh.settings = sanitize_settings(settings);

    // The ground the triangles cover sets the grid.
    bounds: Aabb3;
    triangles := input.indices.count / 3;

    for t: 0..triangles - 1 for k : 0..2 {
        index := input.indices[t * 3 + k];
        if index < 0 || index >= input.vertices.count continue;
        bounds = merge(bounds, input.vertices[index]);
    }

    if is_empty(bounds) {
        for link: input.off_mesh_links array_add(*mesh.off_mesh_links, link);
        assemble(mesh);
        return mesh;
    }

    cs := mesh.settings.cell_size;

    mesh.origin = bounds.min;
    mesh.grid_width = max(1, cast(s32) ceil((bounds.max.x - bounds.min.x) / cs));
    mesh.grid_depth = max(1, cast(s32) ceil((bounds.max.z - bounds.min.z) / cs));

    ts := tile_cells(mesh);

    mesh.tiles_x = (mesh.grid_width + ts - 1) / ts;
    mesh.tiles_z = (mesh.grid_depth + ts - 1) / ts;

    for tz: 0..mesh.tiles_z - 1 for tx : 0..mesh.tiles_x - 1 {
        tile: Nav_Tile;
        tile.x = tx;
        tile.z = tz;
        array_add(*mesh.tiles, tile);
    }

    for link: input.off_mesh_links array_add(*mesh.off_mesh_links, link);

    stats: Nav_Bake_Stats;
    scratch: Bake_Scratch;

    defer free_scratch(*scratch);

    for *tile: mesh.tiles bake_tile(mesh, *scratch, input, tile, *stats);

    assemble(mesh);
    stats.links = cast(s32) mesh.links.count;
    mesh.stats = stats;

    return mesh;
}

// Bakes again the tiles that touch `region` (in world space), after the input changed there. The
// grid, its origin and the settings stay as they were, so geometry outside the original bounds is
// not seen; bake the whole thing again for that. Polygon numbers change, so paths and agents find
// their way again (`version` goes up). Returns what the rebake did.
//
// ```jai
// stats := rebake_navmesh(mesh, input, .{ min = Vec3.{ 0, -1, 0 }, max = Vec3.{ 4, 3, 4 } });
// ```
rebake_navmesh :: (mesh: *Nav_Mesh, input: Nav_Input, region: Aabb3) -> Nav_Bake_Stats {
    stats: Nav_Bake_Stats;
    if mesh.tiles.count == 0 || is_empty(region) return stats;

    scratch: Bake_Scratch;

    defer free_scratch(*scratch);

    cs := mesh.settings.cell_size;
    ts := tile_cells(mesh);

    // A change near a tile's edge can move the erosion in the next tile, so grow the region by
    // the agent's radius.
    margin := mesh.settings.agent_radius + cs;
    x0 := cast(s32) floor((region.min.x - margin - mesh.origin.x) / cs) / ts;
    x1 := cast(s32) floor((region.max.x + margin - mesh.origin.x) / cs) / ts;
    z0 := cast(s32) floor((region.min.z - margin - mesh.origin.z) / cs) / ts;
    z1 := cast(s32) floor((region.max.z + margin - mesh.origin.z) / cs) / ts;

    for tz: max(0, z0)..min(mesh.tiles_z - 1, z1) for tx : max(0, x0)..min(mesh.tiles_x - 1, x1) {
        tile := *mesh.tiles[tz * mesh.tiles_x + tx];
        tile.polys.count = 0;
        tile.vertices.count = 0;
        bake_tile(mesh, *scratch, input, tile, *stats);
    }

    assemble(mesh);
    stats.links = cast(s32) mesh.links.count;
    mesh.stats = stats;

    return stats;
}

// Frees the mesh and everything in it.
close :: (mesh: *Nav_Mesh) {
    for *tile: mesh.tiles {
        array_free(tile.polys);
        array_free(tile.vertices);
    }

    array_free(mesh.tiles);
    array_free(mesh.polys);
    array_free(mesh.vertices);
    array_free(mesh.links);
    array_free(mesh.off_mesh_links);
    array_free(mesh.link_valid);
    array_free(mesh.lookup_start);
    array_free(mesh.lookup_items);
    free(mesh);
}

#scope_module

// Settings made safe: nothing zero or negative that would divide.
sanitize_settings :: (settings: Nav_Build_Settings) -> Nav_Build_Settings {
    s := settings;
    s.cell_size = max(s.cell_size, 0.01);
    s.cell_height = max(s.cell_height, 0.005);
    s.agent_radius = max(s.agent_radius, 0);
    s.agent_height = max(s.agent_height, s.cell_height);
    s.max_climb = max(s.max_climb, 0);
    s.max_slope = clamp(s.max_slope, 1, 89);
    s.max_polygon_cells = clamp(s.max_polygon_cells, 1, 256);
    s.tile_size = max(s.tile_size, 0);

    return s;
}

// How many cells a tile spans along a side.
tile_cells :: (mesh: *Nav_Mesh) -> s32 {
    if mesh.settings.tile_size > 0 return mesh.settings.tile_size;
    return max(1, max(mesh.grid_width, mesh.grid_depth));
}

// Bakes one tile from the input: the polygons and vertices go into `tile`.
bake_tile :: (mesh: *Nav_Mesh, s: *Bake_Scratch, input: Nav_Input, tile: *Nav_Tile, stats: *Nav_Bake_Stats) {
    cfg := *mesh.settings;
    cs := cfg.cell_size;
    ch := cfg.cell_height;
    origin := mesh.origin;

    climb := cast(s32) floor(cfg.max_climb / ch);
    height := cast(s32) ceil(cfg.agent_height / ch);
    radius := cast(s32) ceil(cfg.agent_radius / cs);
    border := radius + 3;

    ts := tile_cells(mesh);
    ix0 := tile.x * ts;
    iz0 := tile.z * ts;
    ix1 := min(mesh.grid_width, ix0 + ts);
    iz1 := min(mesh.grid_depth, iz0 + ts);

    s.min_x = max(0, ix0 - border);
    s.min_z = max(0, iz0 - border);
    s.width = min(mesh.grid_width, ix1 + border) - s.min_x;
    s.depth = min(mesh.grid_depth, iz1 + border) - s.min_z;

    columns := s.width * s.depth;

    array_resize(*s.head, columns);
    for i: 0..columns - 1 s.head[i] = -1;

    s.smin.count = 0;
    s.smax.count = 0;
    s.stop.count = 0;
    s.sarea.count = 0;
    s.sdown.count = 0;
    s.snext.count = 0;
    s.span_free = -1;
    s.span_count = 0;

    // Rasterize the triangles that reach the window.
    window_min_x := origin.x + cast(float) s.min_x * cs;
    window_max_x := origin.x + cast(float) (s.min_x + s.width) * cs;
    window_min_z := origin.z + cast(float) s.min_z * cs;
    window_max_z := origin.z + cast(float) (s.min_z + s.depth) * cs;
    walkable_normal := dcos(radians(cfg.max_slope));

    triangles := input.indices.count / 3;

    for t: 0..triangles - 1 {
        i0 := input.indices[t * 3];
        i1 := input.indices[t * 3 + 1];
        i2 := input.indices[t * 3 + 2];

        if i0 < 0 || i1 < 0 || i2 < 0 || i0 >= input.vertices.count || i1 >= input.vertices.count || i2 >= input.vertices.count continue;

        a := input.vertices[i0];
        b := input.vertices[i1];
        c := input.vertices[i2];

        lo := min(a, min(b, c));
        hi := max(a, max(b, c));

        if hi.x < window_min_x || lo.x > window_max_x || hi.z < window_min_z || lo.z > window_max_z continue;

        normal := cross(b - a, c - a);
        length2 := dot(normal, normal);

        if length2 < 0.000000000001 continue;

        area := NAV_AREA_GROUND;
        if t < input.areas.count area = input.areas[t];
        if area != NAV_AREA_NONE && normal.y / sqrt(length2) <= walkable_normal area = NAV_AREA_NONE;

        stats.triangles += 1;
        down := normal.y < 0 && normal.y * normal.y > 0.25 * length2;

        rasterize_triangle(s, to_grid(a, origin, cs, ch, s.min_x, s.min_z), to_grid(b, origin, cs, ch, s.min_x, s.min_z),
                           to_grid(c, origin, cs, ch, s.min_x, s.min_z), area, down, climb);
    }

    apply_boxes(s, input.boxes, origin, cs, ch);

    filter_low_hanging(s, climb);
    filter_ledges(s, climb, height);
    filter_low_height(s, height);

    stats.spans += s.span_count;

    build_compact(s, climb, height);
    erode(s, radius);

    min_cells := cast(s32) ceil(cfg.min_region_area / (cs * cs));

    stats.regions += label_regions(s, min_cells, mesh.grid_width, mesh.grid_depth);

    for span: s.open if span.area != NAV_AREA_NONE && span.x + s.min_x >= ix0 && span.x + s.min_x < ix1
                          && span.z + s.min_z >= iz0 && span.z + s.min_z < iz1 stats.walkable_spans += 1;

    make_rectangles(mesh, s, tile, ix0, iz0, ix1, iz1, stats);
    stats.tiles += 1;
}

// A world position in the grid space of a window: x and z in cells, y in cell heights.
to_grid :: inline (p: Vec3, origin: Vec3, cs: float, ch: float, min_x: s32, min_z: s32) -> Vec3 {
    return .{ (p.x - origin.x) / cs - cast(float) min_x, (p.y - origin.y) / ch, (p.z - origin.z) / cs - cast(float) min_z };
}
