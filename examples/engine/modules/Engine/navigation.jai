// Navigation in the engine: the `Navigation` module's mesh and crowd, driven by components.
//
// Static colliders (and meshes marked with `Nav_Surface`) are baked into a navmesh; entities with
// `Nav_Agent` walk it. Call `enable_navigation` once, then `bake_navmesh` after the level is
// spawned (the first fixed step bakes by itself if you did not):
//
// ```jai,no_run
// game := create_game(.{ window = false, threads = 0 });
// enable_navigation(game);
// spawn_with(*game.world, Transform.{}, Collider.{ size = .{ 40, 1, 40 } }); // a static collider
// stats := bake_navmesh(game);
// agent := spawn_with(*game.world, Transform.{ position = .{ 2, 0.5, 2 } }, Nav_Agent.{});
// set_destination(game, agent, .{ 30, 0, 30 });
// for 1..600 tick(game, 1.0 / 60);
// ```
//
// What gets baked: every entity with a `Collider` that is static (no `Rigid_Body`, or one of kind
// STATIC, and not a sensor) and every entity with a `Mesh_Renderer` and a `Nav_Surface`. A
// `Nav_Surface` sets the area of the ground (0 makes the thing solid but not walkable: use it for
// walls, whose tops would otherwise be islands of walkable ground) or leaves the entity out.
// The ground is the top of a collider: the entity's origin is the center of its collider, and an
// agent's origin is its feet unless `base_offset` says otherwise.
//
// How it runs, per frame:
// - FIXED_UPDATE (order 80, before characters at 90 and physics at 100): obstacles and agents are
//   made and removed to match the components, destinations are handed to the crowd, the crowd takes
//   one step, and every agent's `Transform` is written (position on the mesh, turned toward where
//   it goes). An entity that also has a `Character_Controller` is not moved by the crowd: the crowd
//   writes the controller's `desired` velocity and learns the character's real position from its
//   `Transform` at the next step, so physics decides where it ends up. An entity with a kinematic
//   `Rigid_Body` is moved by `Transform` as usual, and so pushes dynamic bodies.
// - POST_UPDATE: debug lines, when `Navigation_Service.debug_flags` is not empty.
//
// Entities with an agent or an obstacle should be roots (no `Parent`). Obstacles with `carve` also
// cut the navmesh (the tiles around them are baked again, at most every `carve_interval` seconds);
// the others are only steered around. Everything a slider in the editor needs is in
// `navigation_settings(game)` and `crowd_settings(game)`, whose members carry `@range` notes.

Nav :: #import,dir "../Navigation";

// Marks what goes into the navmesh and how. Without it static colliders are baked as walkable
// ground; with it on an entity that has a `Mesh_Renderer` (and no collider) the render mesh is baked.
Nav_Surface :: struct {
    area: u8 = 1; @range(0,31) // 0: solid, not walkable. 1: ground. 2: grass, 3: water, 4: road, 5+: yours
    ignore: bool; // leave this entity out of the navmesh
}

// A walker. Give the entity `Transform` and this; set `destination` and `has_destination` (or call
// `set_destination`) and the entity walks there along the navmesh, avoiding other agents.
Nav_Agent :: struct {
    speed: float = 3.5; @range(0,30) // top speed, meters per second
    acceleration: float = 12; @range(0.1,100)
    radius: float = 0.4; @range(0.05,3)
    height: float = 1.8; @range(0.2,10)
    stopping_distance: float = 0.15; @range(0,10) // within this of the destination it has arrived
    base_offset: float; @range(-5,5) // how far above the ground the entity's origin is
    avoidance: bool = true; // steer around other agents and obstacles
    face_velocity: bool = true; // turn toward where it goes
    turn_speed: float = 540; @range(0,3600) // degrees per second
    area_mask: u32 = 0xFFFF_FFFE; // bit n: may walk on area n
    destination: Vec3;
    has_destination: bool;
    status: Nav.Nav_Status; @transient // read only: what it is doing
    velocity: Vec3; @transient // read only: how it really moves
    handle: u64; @hidden // the crowd's agent
    applied: bool; @hidden // the destination was handed to the crowd
    applied_destination: Vec3; @hidden
    last_position: Vec3; @hidden // the transform last written
}

// Something agents steer around. The entity's position is the middle of its volume.
Nav_Obstacle :: struct {
    shape: Nav.Nav_Obstacle_Shape;
    radius: float = 0.5; @range(0.05,50) // cylinder
    size: Vec3 = .{ 1, 2, 1 }; @range(0.05,100) // box: full size; the height of a cylinder is size.y
    carve: bool; // also cut the navmesh while it stands there (a cylinder cuts a square)
    handle: u64; @hidden
}

// An off-mesh link: from this entity's position to `end` (or to `target`'s position when it has
// one): a jump, a drop, a ladder. Agents walk to one end and cross.
Nav_Link :: struct {
    end: Vec3;
    target: Entity;
    radius: float = 0.6; @range(0.1,5) // how far from the ends the mesh may be
    bidirectional: bool = true;
    area: u8 = 5; @range(1,31)
}

// The navigation world of a game. Find it with `navigation(game)`.
Navigation_Service :: struct {
    build: Nav.Nav_Build_Settings;
    crowd_settings: Nav.Nav_Crowd_Settings;
    mesh: *Nav.Nav_Mesh;
    query: *Nav.Nav_Query;
    crowd: *Nav.Nav_Crowd;
    debug_flags: Nav.Nav_Debug_Flags; // none: no debug lines
    auto_bake := true; // bake at the first fixed step when there is no mesh yet
    carve_interval: float = 0.5; // seconds between rebakes for carving obstacles
    costs: [Nav.NAV_MAX_AREAS] float = Nav.Nav_Filter.{}.cost; // area costs agents use

    // What the last bake was made of, so that carving can bake a part again.
    vertices: [..] Vec3;
    indices: [..] s32;
    areas: [..] u8;
    boxes: [..] Nav.Nav_Box;
    links: [..] Nav.Nav_Off_Mesh_Link;
    carved: [..] Carved;
    carve_region: Aabb3;
    carve_wait: float;
    stats: Nav.Nav_Bake_Stats;
    baked: bool;

    agent_entities: [..] Entity; // by crowd agent index
    obstacle_entities: [..] Entity; // by crowd obstacle index
    mesh_lines: [..] Nav.Nav_Line;
    mesh_lines_version: u32;
    lines: [..] Nav.Nav_Line;
}

// A carving obstacle, as it was last cut into the mesh.
Carved :: struct {
    entity: Entity;
    box: Nav.Nav_Box;
}

// Starts navigation for a game: makes the service (once; calling again returns the same service)
// and adds its systems. `settings` is used the first time only; change it later through
// `navigation_settings(game)` (it applies to the next bake).
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// service := enable_navigation(game, .{ agent_radius = 0.3 });
// assert(enable_navigation(game) == service);
// assert(navigation_settings(game).agent_radius == 0.3);
// ```
enable_navigation :: (game: *Game, settings := Nav.Nav_Build_Settings.{ tile_size = 64 }) -> *Navigation_Service {
    existing := find_service(game, "navigation");
    if existing return cast(*Navigation_Service) existing;

    register_components(.[Nav_Surface, Nav_Agent, Nav_Obstacle, Nav_Link]);

    service := New(Navigation_Service);
    service.build = settings;
    add_service(game, "navigation", service, close_navigation);

    add_system(game, "navigation", .FIXED_UPDATE, run_navigation, 80);
    add_system(game, "navigation debug", .POST_UPDATE, run_navigation_debug);

    return service;
}

// The navigation service, or null before `enable_navigation`.
navigation :: (game: *Game) -> *Navigation_Service {
    return cast(*Navigation_Service) find_service(game, "navigation");
}

// The settings of the next bake; the editor shows a slider for each member (read their `@range`
// notes with `type_info(Nav.Nav_Build_Settings)` and `member_range`). Null before `enable_navigation`.
navigation_settings :: (game: *Game) -> *Nav.Nav_Build_Settings {
    service := navigation(game);
    if !service return null;
    return *service.build;
}

// The crowd's steering settings, which apply at once. Null before `enable_navigation`.
crowd_settings :: (game: *Game) -> *Nav.Nav_Crowd_Settings {
    service := navigation(game);
    if !service return null;
    return *service.crowd_settings;
}

// The baked mesh, or null before the first bake.
navmesh :: (game: *Game) -> *Nav.Nav_Mesh {
    service := navigation(game);
    if !service return null;
    return service.mesh;
}

// What the last bake did.
navigation_stats :: (game: *Game) -> Nav.Nav_Bake_Stats {
    service := navigation(game);
    if !service return .{};
    return service.stats;
}

// What the crowd did in its last step.
crowd_stats :: (game: *Game) -> Nav.Nav_Crowd_Stats {
    service := navigation(game);
    if !service || !service.crowd return .{};
    return service.crowd.stats;
}

// Bakes the navmesh from the scene's static colliders and `Nav_Surface` entities, and the off-mesh
// links of `Nav_Link` entities, with `navigation_settings`. Agents stand where they are on the new
// mesh and find their paths again. Returns what the bake did (all zero before `enable_navigation`).
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// enable_navigation(game);
// spawn_with(*game.world, Transform.{ position = .{ 0, -0.5, 0 } }, Collider.{ size = .{ 20, 1, 20 } });
// stats := bake_navmesh(game);
// assert(stats.polygons > 0 && navmesh(game).polys.count == stats.polygons);
// ```
bake_navmesh :: (game: *Game) -> Nav.Nav_Bake_Stats {
    service := navigation(game);
    if !service return .{};

    update_world_matrices(*game.world);
    gather_geometry(service, game);
    gather_carving(service, game, false);

    mesh := Nav.bake_navmesh(navigation_input(service), service.build);

    install_mesh(service, mesh);
    service.baked = true;
    service.stats = mesh.stats;

    return mesh.stats;
}

// Takes a mesh baked elsewhere (loaded from `load_navmesh_data`, say) in place of the current one.
// The service owns it from now on.
set_navmesh :: (game: *Game, mesh: *Nav.Nav_Mesh) {
    service := navigation(game);
    if !service {
        Nav.close(mesh);
        return;
    }

    install_mesh(service, mesh);
    service.baked = true;
    service.stats = mesh.stats;
}

// Writes the baked mesh into `out` (cleared first), to be saved next to a scene and loaded with
// `load_navmesh_data` so that the level does not bake again. Does nothing before the first bake.
save_navmesh_data :: (game: *Game, out: *[..] u8) {
    out.count = 0;
    service := navigation(game);
    if !service || !service.mesh return;
    Nav.save_navmesh(service.mesh, out);
}

// Loads a mesh saved with `save_navmesh_data`. Returns false (and keeps the current mesh) if the
// bytes are damaged.
load_navmesh_data :: (game: *Game, bytes: [] u8) -> bool {
    if !navigation(game) return false;

    mesh := Nav.load_navmesh(bytes);
    if !mesh return false;

    set_navmesh(game, mesh);

    return true;
}

// Sends an agent to the point on the navmesh nearest to `point`. Returns false if the entity has
// no `Nav_Agent`.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// agent := spawn_with(*game.world, Transform.{}, Nav_Agent.{});
// assert(set_destination(game, agent, .{ 5, 0, 5 }));
// assert(get(*game.world, agent, Nav_Agent).has_destination);
// ```
set_destination :: (game: *Game, e: Entity, point: Vec3) -> bool {
    agent := get(*game.world, e, Nav_Agent);
    if !agent return false;

    agent.destination = point;
    agent.has_destination = true;

    return true;
}

// Stops an agent where it is.
clear_destination :: (game: *Game, e: Entity) {
    agent := get(*game.world, e, Nav_Agent);
    if agent agent.has_destination = false;
}

// Whether an agent has arrived at its destination.
has_arrived :: (game: *Game, e: Entity) -> bool {
    agent := get(*game.world, e, Nav_Agent);
    return agent != null && agent.status == .ARRIVED;
}

// The path between two points on the navmesh, pulled tight, written to `out` (cleared first).
// Returns how much of it was found; FAILED when a point is not near the mesh or there is no mesh.
find_nav_path :: (game: *Game, from: Vec3, to: Vec3, out: *[..] Vec3, area_mask := 0xFFFF_FFFE) -> Nav.Nav_Path_Status {
    out.count = 0;
    service := navigation(game);
    if !service || !service.query return .FAILED;

    filter := Nav.Nav_Filter.{ allowed = cast(u32) area_mask };
    filter.cost = service.costs;

    return Nav.find_path_points(service.query, from, to, filter, out);
}

// The point of the navmesh nearest to `point` within `extents`, and whether there is one.
nearest_nav_point :: (game: *Game, point: Vec3, extents := Vec3.{ 2, 4, 2 }) -> Vec3, bool {
    service := navigation(game);
    if !service || !service.mesh return point, false;

    poly, at := Nav.nearest_poly(service.mesh, point, extents);
    return at, poly >= 0;
}

// A random point on the navmesh, from the game's random generator (so it replays). Polygons are
// picked in proportion to their area.
random_nav_point :: (game: *Game) -> Vec3, bool {
    service := navigation(game);
    if !service || !service.query return .{}, false;

    filter := Nav.Nav_Filter.{};
    point, _, ok := Nav.random_point(service.query, *game.rng, *filter);

    return point, ok;
}

// The first point where a ray over the ground hits the navmesh's ground: casts from `origin` along
// `direction` against the mesh's polygons and returns the nearest hit. For clicking: pass a ray
// from the camera. False when the ray misses.
raycast_navmesh :: (game: *Game, origin: Vec3, direction: Vec3, max_distance: float = 1000) -> Vec3, bool {
    service := navigation(game);
    if !service || !service.mesh return .{}, false;

    mesh := service.mesh;
    length := sqrt(dot(direction, direction));

    if length < 0.000001 return .{}, false;

    ray := Ray3.{ origin = origin, direction = direction * (1 / length) };
    best := max_distance;
    found := false;
    point: Vec3;

    for *p: mesh.polys {
        _, near := raycast(ray, inflate(p.bounds, 0.05), best);
        if !near continue;

        for k: 1..p.vertex_count - 2 {
            a := mesh.vertices[p.first_vertex];
            b := mesh.vertices[p.first_vertex + k];
            c := mesh.vertices[p.first_vertex + k + 1];
            hit, ok := raycast(ray, Triangle3.{ a, b, c }, best);

            if ok && hit.distance < best {
                best = hit.distance;
                point = hit.point;
                found = true;
            }
        }
    }

    return point, found;
}

// Draws the navmesh and the crowd into the game's debug lines now (it also happens by itself in
// POST_UPDATE when `debug_flags` is set).
draw_navigation :: (game: *Game, flags: Nav.Nav_Debug_Flags) {
    service := navigation(game);
    if !service || !service.mesh return;

    if service.mesh_lines_version != service.mesh.version || service.mesh_lines.count == 0 {
        service.mesh_lines.count = 0;
        Nav.debug_mesh(service.mesh, *service.mesh_lines, flags & (.POLYGONS | .BOUNDARIES | .CONNECTIONS | .OFF_MESH));
        service.mesh_lines_version = service.mesh.version;
    }

    for service.mesh_lines line(*game.debug, it.a, it.b, it.color);

    service.lines.count = 0;
    if service.crowd Nav.debug_crowd(service.crowd, *service.lines, flags & (.PATHS | .AGENTS | .OBSTACLES));
    for service.lines line(*game.debug, it.a, it.b, it.color);
}

#scope_file

Basic :: #import "Basic";

#scope_module

close_navigation :: (game: *Game, data: *void) {
    service := cast(*Navigation_Service) data;
    if service.crowd Nav.close(service.crowd);
    if service.query Nav.close(service.query);
    if service.mesh Nav.close(service.mesh);

    array_free(service.vertices);
    array_free(service.indices);
    array_free(service.areas);
    array_free(service.boxes);
    array_free(service.links);
    array_free(service.carved);
    array_free(service.agent_entities);
    array_free(service.obstacle_entities);
    array_free(service.mesh_lines);
    array_free(service.lines);
    Basic.free(service);
}

// The bake input made of the service's cache.
navigation_input :: (service: *Navigation_Service) -> Nav.Nav_Input {
    return .{ vertices = service.vertices, indices = service.indices, areas = service.areas,
              boxes = service.boxes, off_mesh_links = service.links };
}

// Makes the mesh the service's, with a query and a crowd on it.
install_mesh :: (service: *Navigation_Service, mesh: *Nav.Nav_Mesh) {
    old_mesh := service.mesh;
    old_query := service.query;

    service.mesh = mesh;
    service.query = Nav.create_query(mesh);
    service.mesh_lines.count = 0;

    if service.crowd {
        Nav.set_crowd_mesh(service.crowd, mesh);
    } else {
        service.crowd = Nav.create_crowd(mesh, service.crowd_settings);
    }

    if old_query Nav.close(old_query);
    if old_mesh Nav.close(old_mesh);
}

// Whether a collider is static ground: no body, or a static one that is not a sensor.
is_static_collider :: (game: *Game, e: Entity) -> bool {
    body := get(*game.world, e, Rigid_Body);
    return body == null || (body.kind == .STATIC && !body.sensor);
}

// Fills the cache with the triangles and links of the scene.
gather_geometry :: (service: *Navigation_Service, game: *Game) {
    service.vertices.count = 0;
    service.indices.count = 0;
    service.areas.count = 0;
    service.links.count = 0;
    world := *game.world;

    for view: query(world, .[Transform, Collider]) {
        for e, i: entities(view) {
            surface := get(world, e, Nav_Surface);
            if surface && surface.ignore continue;
            if !is_static_collider(game, e) continue;

            area := ifx surface then surface.area else Nav.NAV_AREA_GROUND;

            add_collider_triangles(service, game, e, area);
        }
    }

    for view: query(world, .[Transform, Mesh_Renderer, Nav_Surface], .[Collider]) {
        for e: entities(view) {
            surface := get(world, e, Nav_Surface);
            if surface.ignore continue;

            renderer := get(world, e, Mesh_Renderer);
            add_mesh_triangles(service, game, renderer.mesh, world_transform(world, e), .{}, surface.area);
        }
    }

    for view: query(world, .[Transform, Nav_Link]) {
        for e: entities(view) {
            link := get(world, e, Nav_Link);
            end := link.end;

            if link.target != NO_ENTITY && alive(world, link.target) end = world_position(world, link.target);

            array_add(*service.links, .{ start = world_position(world, e), end = end, radius = link.radius,
                                         bidirectional = link.bidirectional, area = link.area });
        }
    }
}

// The oriented box a carving obstacle cuts out.
carve_box :: (o: *Nav_Obstacle, t: Transform) -> Nav.Nav_Box {
    half := o.size * t.scale * 0.5;

    if o.shape == .CYLINDER {
        r := o.radius * max(t.scale.x, t.scale.z);
        half = .{ r, o.size.y * t.scale.y * 0.5, r };
    }

    return .{ center = t.position, half = half, rotation = t.rotation, area = Nav.NAV_AREA_NONE };
}

// Collects the carving obstacles into the cache's boxes. With `report`, returns whether any
// changed since the last bake and adds where to `carve_region`.
gather_carving :: (service: *Navigation_Service, game: *Game, report: bool) -> bool {
    world := *game.world;
    changed := false;

    service.boxes.count = 0;

    // The carved records of the entities that still carve: updated in place; the rest are gone.
    seen: [..] bool;

    defer array_free(seen);
    for service.carved array_add(*seen, false);

    for view: query(world, .[Transform, Nav_Obstacle]) {
        for e: entities(view) {
            o := get(world, e, Nav_Obstacle);
            if !o.carve continue;

            box := carve_box(o, world_transform(world, e));

            array_add(*service.boxes, box);

            found := false;

            for *c, i: service.carved if c.entity == e {
                found = true;
                seen[i] = true;

                if c.box.center != box.center || c.box.half != box.half || c.box.rotation != box.rotation {
                    changed = true;

                    if report {
                        service.carve_region = merge(service.carve_region, box_bounds(c.box));
                        service.carve_region = merge(service.carve_region, box_bounds(box));
                    }

                    c.box = box;
                }
            }

            if !found {
                changed = true;
                if report service.carve_region = merge(service.carve_region, box_bounds(box));
                array_add(*service.carved, .{ e, box });
                array_add(*seen, true);
            }
        }
    }

    // Records of obstacles that stopped carving or went away.
    i := service.carved.count - 1;
    while i >= 0 {
        if !seen[i] {
            changed = true;
            if report service.carve_region = merge(service.carve_region, box_bounds(service.carved[i].box));

            service.carved[i] = service.carved[service.carved.count - 1];
            seen[i] = seen[seen.count - 1];
            service.carved.count -= 1;
            seen.count -= 1;
        }

        i -= 1;
    }

    return changed;
}

// The world-space box around an oriented box.
box_bounds :: (box: Nav.Nav_Box) -> Aabb3 {
    bounds: Aabb3;

    for corner: 0..7 {
        local := Vec3.{
            ifx corner & 1 then box.half.x else -box.half.x,
            ifx corner & 2 then box.half.y else -box.half.y,
            ifx corner & 4 then box.half.z else -box.half.z,
        };

        bounds = merge(bounds, box.center + box.rotation * local);
    }

    return bounds;
}

// Adds one triangle, turned so that it faces the way the three outward directions point.
add_triangle :: (service: *Navigation_Service, a: Vec3, b: Vec3, c: Vec3, outward: Vec3, area: u8) {
    first := cast(s32) service.vertices.count;

    array_add(*service.vertices, a);

    if dot(cross(b - a, c - a), outward) >= 0 {
        array_add(*service.vertices, b);
        array_add(*service.vertices, c);
    } else {
        array_add(*service.vertices, c);
        array_add(*service.vertices, b);
    }

    array_add(*service.indices, first, first + 1, first + 2);
    array_add(*service.areas, area);
}

// Adds the triangles of a collider, in world space.
add_collider_triangles :: (service: *Navigation_Service, game: *Game, e: Entity, area: u8) {
    world := *game.world;
    collider := get(world, e, Collider);
    t := world_transform(world, e);

    if collider.shape == {
        case .BOX;
            half := collider.size * 0.5;

            // Six faces: a normal and two tangents with u x v = normal.
            Face :: struct {
                n: Vec3;
                u: Vec3;
                v: Vec3;
            }

            faces :: Face.[
                .{ .{ 1, 0, 0 }, .{ 0, 1, 0 }, .{ 0, 0, 1 } }, .{ .{ -1, 0, 0 }, .{ 0, 0, 1 }, .{ 0, 1, 0 } },
                .{ .{ 0, 1, 0 }, .{ 0, 0, 1 }, .{ 1, 0, 0 } }, .{ .{ 0, -1, 0 }, .{ 1, 0, 0 }, .{ 0, 0, 1 } },
                .{ .{ 0, 0, 1 }, .{ 1, 0, 0 }, .{ 0, 1, 0 } }, .{ .{ 0, 0, -1 }, .{ 0, 1, 0 }, .{ 1, 0, 0 } },
            ];

            for f: faces {
                corners: [4] Vec3;

                for k: 0..3 {
                    su := ifx k == 1 || k == 2 then 1.0 else -1.0;
                    sv := ifx k >= 2 then 1.0 else -1.0;
                    corners[k] = transform_point(t, collider.offset + (f.n + f.u * su + f.v * sv) * half);
                }

                outward := transform_direction(t, f.n * half);

                add_triangle(service, corners[0], corners[1], corners[2], outward, area);
                add_triangle(service, corners[0], corners[2], corners[3], outward, area);
            }

        case .SPHERE; add_round_triangles(service, t, collider.offset, collider.radius, 0, area);
        case .CAPSULE; add_round_triangles(service, t, collider.offset, collider.radius, collider.height * 0.5, area);
        case .CONVEX_HULL; add_mesh_triangles(service, game, collider.mesh, t, collider.offset, area);
        case .TRIANGLE_MESH; add_mesh_triangles(service, game, collider.mesh, t, collider.offset, area);
    }
}

// The triangles of a sphere or, with `half_length` above zero, a capsule standing along y.
add_round_triangles :: (service: *Navigation_Service, t: Transform, offset: Vec3, radius: float, half_length: float, area: u8) {
    rings :: 8;
    segments :: 12;
    r := radius * max(t.scale.x, max(t.scale.y, t.scale.z));
    scale := Transform.{ position = t.position, rotation = t.rotation };
    center := transform_point(t, offset);

    // Ring k runs from the top pole (0) to the bottom pole (rings); the upper half sits half_length
    // above the middle and the lower half below it.
    points: [(rings + 1) * segments] Vec3;
    middles: [(rings + 1) * segments] Vec3;

    for k: 0..rings {
        polar := cast(float) k * PI / rings;
        s_polar := dsin(polar);
        c_polar := dcos(polar);
        shift := ifx k * 2 <= rings then half_length else -half_length;
        shift *= t.scale.y;

        for j: 0..segments - 1 {
            azimuth := cast(float) j * TAU / segments;
            direction := Vec3.{ s_polar * dcos(azimuth), c_polar, s_polar * dsin(azimuth) };
            middle := center + scale.rotation * .{ 0, shift, 0 };

            middles[k * segments + j] = middle;
            points[k * segments + j] = middle + scale.rotation * (direction * r);
        }
    }

    for k: 0..rings - 1 for j : 0..segments - 1 {
        n := (j + 1) % segments;
        a := k * segments + j;
        b := k * segments + n;
        c := (k + 1) * segments + n;
        d := (k + 1) * segments + j;

        add_triangle(service, points[a], points[b], points[c], points[a] - middles[a] + points[c] - middles[c], area);
        add_triangle(service, points[a], points[c], points[d], points[a] - middles[a] + points[c] - middles[c], area);
    }
}

// The triangles of a mesh asset in world space, each turned to face the way the mesh's normals do.
add_mesh_triangles :: (service: *Navigation_Service, game: *Game, handle: Mesh_Handle, t: Transform, offset: Vec3, area: u8) {
    mesh := get(*game.assets.meshes, handle);
    if !mesh return;

    i := 0;
    while i + 2 < mesh.indices.count {
        va := mesh.vertices[mesh.indices[i]];
        vb := mesh.vertices[mesh.indices[i + 1]];
        vc := mesh.vertices[mesh.indices[i + 2]];

        i += 3;

        outward := t.rotation * (va.normal + vb.normal + vc.normal);

        add_triangle(service, transform_point(t, va.position + offset), transform_point(t, vb.position + offset),
                     transform_point(t, vc.position + offset), outward, area);
    }
}

// The agent a component names, or an invalid id.
agent_id_of :: inline (agent: *Nav_Agent) -> Nav.Nav_Agent_Id {
    if agent.handle == 0 return .{};
    return .{ cast(s32) (agent.handle >> 32) - 1, cast(u32) (agent.handle & 0xFFFF_FFFF) };
}

// The component handle of a crowd agent.
pack_agent_id :: inline (id: Nav.Nav_Agent_Id) -> u64 {
    return ((cast(u64) (id.index + 1)) << 32) | cast(u64) id.generation;
}

// The obstacle a component names, or an invalid id.
obstacle_id_of :: inline (o: *Nav_Obstacle) -> Nav.Nav_Obstacle_Id {
    if o.handle == 0 return .{};
    return .{ cast(s32) (o.handle >> 32) - 1, cast(u32) (o.handle & 0xFFFF_FFFF) };
}

// Makes the crowd's obstacles and agents match the components.
sync_crowd :: (service: *Navigation_Service, game: *Game) {
    world := *game.world;
    crowd := service.crowd;

    // Obstacles whose entity or component is gone.
    array_resize(*service.obstacle_entities, crowd.obstacles.count);

    for *o, i: crowd.obstacles {
        if !o.active continue;

        e := service.obstacle_entities[i];
        component := get(world, e, Nav_Obstacle);

        if !alive(world, e) || !component || component.handle != pack_obstacle_id(.{ cast(s32) i, o.generation }) {
            Nav.remove_obstacle(crowd, .{ cast(s32) i, o.generation });
        }
    }

    for view: query(world, .[Transform, Nav_Obstacle]) {
        for e: entities(view) {
            o := get(world, e, Nav_Obstacle);
            t := world_transform(world, e);

            right := t.rotation * .{ 1, 0, 0 };
            height := o.size.y * t.scale.y;
            shape := Nav.Nav_Crowd_Obstacle.{
                shape = o.shape,
                position = .{ t.position.x, t.position.y - height * 0.5, t.position.z },
                radius = o.radius * max(t.scale.x, t.scale.z),
                half = .{ o.size.x * t.scale.x * 0.5, o.size.z * t.scale.z * 0.5 },
                yaw = datan2(right.z, right.x),
                height = height,
            };

            id := obstacle_id_of(o);
            existing := Nav.get_obstacle(crowd, id);

            if existing {
                active := existing.active;
                generation := existing.generation;

                existing.* = shape;
                existing.active = active;
                existing.generation = generation;
            } else {
                id = Nav.add_obstacle(crowd, shape);
                o.handle = pack_obstacle_id(id);
                array_resize(*service.obstacle_entities, crowd.obstacles.count);
                service.obstacle_entities[id.index] = e;
            }
        }
    }

    // Agents whose entity or component is gone.
    array_resize(*service.agent_entities, crowd.agents.count);

    for *a, i: crowd.agents {
        if !a.active continue;

        e := service.agent_entities[i];
        component := get(world, e, Nav_Agent);

        if !alive(world, e) || !component || component.handle != pack_agent_id(.{ cast(s32) i, a.generation }) {
            Nav.remove_agent(crowd, .{ cast(s32) i, a.generation });
        }
    }

    for view: query(world, .[Transform, Nav_Agent]) {
        for e: entities(view) {
            agent := get(world, e, Nav_Agent);
            t := get(world, e, Transform);
            controller := get(world, e, Character_Controller);

            offset := agent.base_offset;

            if controller offset = controller.height * 0.5;

            feet := t.position - Vec3.{ 0, offset, 0 };

            params := Nav.Nav_Agent_Params.{
                radius = agent.radius,
                height = agent.height,
                max_speed = agent.speed,
                max_acceleration = agent.acceleration,
                stopping_distance = agent.stopping_distance,
                avoid = agent.avoidance,
            };
            params.filter.cost = service.costs;
            params.filter.allowed = agent.area_mask;

            id := agent_id_of(agent);
            a := Nav.get_agent(crowd, id);

            if !a {
                id = Nav.add_agent(crowd, feet, params);
                if id.index < 0 {
                    agent.status = .LOST;
                    continue;
                }

                agent.handle = pack_agent_id(id);
                agent.applied = false;
                agent.last_position = t.position;
                array_resize(*service.agent_entities, crowd.agents.count);
                service.agent_entities[id.index] = e;
                a = Nav.get_agent(crowd, id);
            } else {
                a.params = params;

                if controller {
                    // Physics moves it: the crowd learns where it is.
                    Nav.place_agent(crowd, id, feet);
                } else if distance(t.position, agent.last_position) > 0.01 {
                    // Something else moved it: it starts over from there.
                    Nav.teleport_agent(crowd, id, feet);
                    agent.applied = false;
                }
            }

            // Destinations.
            if agent.has_destination && (!agent.applied || agent.destination != agent.applied_destination) {
                Nav.set_target(crowd, id, agent.destination);
                agent.applied = true;
                agent.applied_destination = agent.destination;
            } else if !agent.has_destination && agent.applied {
                Nav.clear_target(crowd, id);
                agent.applied = false;
            }
        }
    }
}

// The component handle of a crowd obstacle.
pack_obstacle_id :: inline (id: Nav.Nav_Obstacle_Id) -> u64 {
    return ((cast(u64) (id.index + 1)) << 32) | cast(u64) id.generation;
}

// Writes what the crowd decided back to the entities.
apply_crowd :: (service: *Navigation_Service, game: *Game, dt: float) {
    world := *game.world;
    crowd := service.crowd;

    for view: query(world, .[Transform, Nav_Agent]) {
        for e: entities(view) {
            agent := get(world, e, Nav_Agent);
            t := get(world, e, Transform);
            a := Nav.get_agent(crowd, agent_id_of(agent));

            if !a continue;

            agent.status = a.status;
            agent.velocity = a.velocity;
            controller := get(world, e, Character_Controller);

            if controller {
                // The character moves by what the crowd wants; physics keeps it on the ground.
                controller.desired = .{ a.steered_velocity.x, 0, a.steered_velocity.z };
                if a.status != .MOVING && a.status != .PENDING controller.desired = .{};
            } else {
                t.position = a.position + Vec3.{ 0, agent.base_offset, 0 };
            }

            agent.last_position = t.position;

            speed2 := a.velocity.x * a.velocity.x + a.velocity.z * a.velocity.z;
            if agent.face_velocity && speed2 > 0.04 {
                target := facing(.{ a.velocity.x, 0, a.velocity.z });
                t.rotation = turn_toward(t.rotation, target, agent.turn_speed * dt);
            }
        }
    }
}

// Turns a rotation toward another by at most `max_degrees`.
turn_toward :: (from: Quat, to: Quat, max_degrees: float) -> Quat {
    d := abs(from.x * to.x + from.y * to.y + from.z * to.z + from.w * to.w);
    angle := 2 * dacos(min(d, 1));
    limit := radians(max_degrees);

    if angle <= limit || angle < 0.0001 return to;

    return nlerp(from, to, limit / angle);
}

// The navigation system: bakes if asked to, carves, then steps the crowd.
run_navigation :: (game: *Game) {
    service := navigation(game);
    dt := game.time.fixed_dt;

    if !service.mesh && service.auto_bake && !service.baked bake_navmesh(game);
    if !service.crowd return;

    // Carving obstacles that moved cut the mesh again, not oftener than every `carve_interval`.
    service.carve_wait += dt;
    if service.baked && service.carve_wait >= service.carve_interval {
        if gather_carving(service, game, true) {
            service.carve_wait = 0;
            service.stats = Nav.rebake_navmesh(service.mesh, navigation_input(service), service.carve_region);
            service.carve_region = .{};
        }
    }

    service.crowd.settings = service.crowd_settings;
    sync_crowd(service, game);
    Nav.update_crowd(service.crowd, dt);
    apply_crowd(service, game, dt);
}

// Draws the navigation debug lines.
run_navigation_debug :: (game: *Game) {
    service := navigation(game);
    if service.debug_flags == 0 return;
    draw_navigation(game, service.debug_flags);
}
