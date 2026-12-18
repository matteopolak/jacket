// Public types of the navigation module: areas, settings, input, the mesh and its parts.

// What kind of ground a polygon is. Costs per area are set in a `Nav_Filter`. Area 0 is solid
// ground that cannot be walked on; the others (up to 31) are free for a game to use.
NAV_AREA_NONE :: cast(u8) 0;
NAV_AREA_GROUND :: cast(u8) 1;
NAV_AREA_GRASS :: cast(u8) 2;
NAV_AREA_WATER :: cast(u8) 3;
NAV_AREA_ROAD :: cast(u8) 4;
NAV_AREA_JUMP :: cast(u8) 5; // the default area of off-mesh links
NAV_MAX_AREAS :: 32;

// A polygon, link or agent that does not exist.
NAV_INVALID :: cast(s32) -1;

// What a bake makes of the input. The `@range` notes are the bounds the editor's sliders use.
//
// ```jai
// settings := Nav_Build_Settings.{ agent_radius = 0.3, cell_size = 0.2 };
// ```
Nav_Build_Settings :: struct {
    cell_size: float = 0.25; @range(0.05,2) // meters, on the ground plane; smaller is finer and slower
    cell_height: float = 0.1; @range(0.02,1) // meters, vertically
    agent_radius: float = 0.4; @range(0,4)
    agent_height: float = 1.8; @range(0.2,10)
    max_climb: float = 0.4; @range(0,3) // the tallest step an agent walks up or down
    max_slope: float = 45; @range(1,89) // degrees; steeper ground is not walkable
    min_region_area: float = 1; @range(0,200) // square meters; smaller islands are dropped
    flatness: float = 0.12; @range(0,1) // how far a polygon may stray from the ground it covers, meters
    max_polygon_cells: s32 = 24; @range(1,128) // the longest side of a polygon, in cells
    tile_size: s32 = 0; @range(0,512) // cells per tile side; 0 bakes one tile
}

// An oriented box that changes what is under it. With `area` 0 it blocks (nothing is walkable
// inside it); with another area the walkable ground inside takes that area.
Nav_Box :: struct {
    center: Vec3;
    half: Vec3 = .{ 0.5, 0.5, 0.5 };
    rotation: Quat;
    area: u8; // NAV_AREA_NONE blocks
}

// A connection between two points that are not joined by walkable ground: a jump, a drop or a
// ladder. Agents walk to `start`, cross to `end` and carry on. `radius` is how far from the point
// the mesh may be.
Nav_Off_Mesh_Link :: struct {
    start: Vec3;
    end: Vec3;
    radius: float = 0.6;
    bidirectional := true;
    area: u8 = NAV_AREA_JUMP;
}

// What to bake: triangles in world space (three indices each) and what to do with them.
//
// ```jai
// input := Nav_Input.{ vertices = vertices, indices = indices, areas = areas, boxes = boxes };
// ```
Nav_Input :: struct {
    vertices: [] Vec3;
    indices: [] s32;
    areas: [] u8; // per triangle; empty: every triangle is NAV_AREA_GROUND. Area 0 is solid but not walkable
    boxes: [] Nav_Box;
    off_mesh_links: [] Nav_Off_Mesh_Link;
}

// A walkable rectangle, or in general a convex polygon, of the mesh. Its ground is a plane:
// the height at (x, z) is `center.y + slope.x * (x - center.x) + slope.y * (z - center.z)`.
Nav_Poly :: struct {
    first_vertex: s32; // into `Nav_Mesh.vertices`, counter-clockwise seen from above
    vertex_count: s32;
    first_link: s32; // into `Nav_Mesh.links`
    link_count: s32;
    area: u8;
    tile: s32;
    region: s32;
    center: Vec3;
    slope: Vec2;
    bounds: Aabb3;
    cells: [4] s32; // the grid cells the polygon covers: min x, min z, max x, max z (inclusive)
}

// What a link joins.
Nav_Connection_Kind :: enum u8 {
    EDGE; // two polygons that share part of an edge
    OFF_MESH; // an off-mesh link
}

// A way from one polygon to another. For an edge link `a` and `b` are the ends of the shared
// part of the edge, `a` on the left when walking across it; for an off-mesh link they are where
// the agent leaves and where it lands.
Nav_Connection :: struct {
    to: s32;
    kind: Nav_Connection_Kind;
    edge: s32; // the edge of the polygon the link leaves by, -1 for off-mesh links
    a: Vec3;
    b: Vec3;
    off_mesh: s32; // index of the off-mesh link, -1 for edge links
    area: u8; // the area the crossing costs (edge links: the polygon's own)
}

// Everything one tile of the grid made.
Nav_Tile :: struct {
    x: s32;
    z: s32;
    polys: [..] Nav_Poly;
    vertices: [..] Vec3;
}

// What a bake or rebake did, counted rather than timed.
Nav_Bake_Stats :: struct {
    tiles: s32; // tiles baked
    triangles: s32; // triangles rasterized
    spans: s32; // heightfield spans made
    walkable_spans: s32; // spans left walkable after filtering and erosion
    regions: s32; // connected walkable regions kept
    polygons: s32; // polygons made
    links: s32; // links in the whole mesh afterwards
}

// A navigation mesh. Make one with `bake_navmesh`, free it with `close`. `version` goes up whenever
// the polygons change, so anything that remembers polygon indices (agents, paths) knows to look
// again.
Nav_Mesh :: struct {
    settings: Nav_Build_Settings;
    origin: Vec3; // world position of grid corner (0, 0) at the lowest height
    grid_width: s32; // cells along x
    grid_depth: s32; // cells along z
    tiles_x: s32;
    tiles_z: s32;
    tiles: [..] Nav_Tile;

    polys: [..] Nav_Poly;
    vertices: [..] Vec3;
    links: [..] Nav_Connection;
    off_mesh_links: [..] Nav_Off_Mesh_Link;
    link_valid: [..] bool; // per off-mesh link: both ends found a polygon
    version: u32;
    stats: Nav_Bake_Stats; // of the last bake

    // A grid over the polygons' bounds, for finding the ones near a point.
    lookup_cell: float;
    lookup_width: s32;
    lookup_depth: s32;
    lookup_start: [..] s32;
    lookup_items: [..] s32;
    bounds: Aabb3;
}

// How an agent weighs the ground it walks on: a cost multiplier per area, and which areas it may
// enter at all.
//
// ```jai
// filter: Nav_Filter;
// filter.cost[NAV_AREA_WATER] = 5;
// filter.allowed &= ~(1 << NAV_AREA_ROAD);
// ```
Nav_Filter :: struct {
    cost: [NAV_MAX_AREAS] float = .[
        0, 1, 2, 4, 0.5, 1.5, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    ];
    allowed: u32 = 0xFFFF_FFFE; // bit `n` set: area `n` may be entered
}

// How much of a path a query found.
Nav_Path_Status :: enum u8 {
    FAILED; // no polygon at the start or end, or nothing found
    COMPLETE; // the path reaches the end
    PARTIAL; // the end cannot be reached: the path ends at the nearest polygon the search got to
}

// A found chain of polygons. `links[i]` is the link taken from `polys[i]` to `polys[i + 1]`.
Nav_Path :: struct {
    polys: [..] s32;
    links: [..] s32;
    status: Nav_Path_Status;
}

// Releases the arrays of a path.
free :: (path: *Nav_Path) {
    array_free(path.polys);
    array_free(path.links);
}

// What a point of a straight path is.
Nav_Point_Flags :: enum_flags u8 {
    START;
    END;
    OFF_MESH_START; // the agent leaves the ground here
    OFF_MESH_END; // and lands here
}

// One corner of a straight path.
Nav_Path_Point :: struct {
    position: Vec3;
    flags: Nav_Point_Flags;
    index: s32; // index in the polygon path of the polygon the point lies on or enters
    link: s32; // for off-mesh points: the link taken
}

// What a ray along the surface found.
Nav_Ray_Hit :: struct {
    hit: bool; // the ray ran into the edge of the mesh
    t: float; // how far along the ray, 0 to 1 (1 when nothing was hit)
    point: Vec3;
    normal: Vec3; // of the edge hit, pointing out of the mesh
    poly: s32; // the polygon the ray ended in
    cost: float; // what the walk cost: its length on each area times that area's cost
}
