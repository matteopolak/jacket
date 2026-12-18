// The crowd: agents that walk paths over the mesh and avoid each other and dynamic obstacles.

MAX_CORRIDOR :: 256; // polygons an agent keeps of its path
MAX_NEIGHBORS :: 8;
MAX_NEAR_OBSTACLES :: 8;
AVOIDANCE_DIRECTIONS :: 12;

// A handle to an agent of a crowd. Stale handles are safe: lookups with them fail.
Nav_Agent_Id :: struct {
    index: s32 = -1;
    generation: u32;
}

operator == :: (a: Nav_Agent_Id, b: Nav_Agent_Id) -> bool {
    return a.index == b.index && a.generation == b.generation;
}

operator != :: (a: Nav_Agent_Id, b: Nav_Agent_Id) -> bool {
    return !(a == b);
}

// A handle to an obstacle of a crowd.
Nav_Obstacle_Id :: struct {
    index: s32 = -1;
    generation: u32;
}

// What an agent is doing.
Nav_Status :: enum u8 {
    IDLE; // no destination
    PENDING; // has a destination, waiting for its path
    MOVING; // following its path
    ARRIVED; // reached the destination
    UNREACHABLE; // the destination cannot be reached; the agent went as near as it could
    OFF_MESH; // crossing an off-mesh link
    LOST; // not on the mesh (it was moved, or the mesh changed under it)
}

// How an agent looks and moves. Set when it is added; change later through `get_agent`.
Nav_Agent_Params :: struct {
    radius: float = 0.4; @range(0.05,3)
    height: float = 1.8; @range(0.2,10)
    max_speed: float = 3.5; @range(0,30)
    max_acceleration: float = 12; @range(0.1,100)
    stopping_distance: float = 0.15; @range(0,10) // within this of the destination counts as arrived
    avoid: bool = true; // steer around other agents and obstacles
    filter: Nav_Filter; // what ground it may walk on and what it costs
}

// Every tunable of the crowd's steering. The `@range` notes are the bounds sliders use.
Nav_Crowd_Settings :: struct {
    neighbor_range: float = 3; @range(0.5,20) // agents and obstacles this near are avoided
    horizon_time: float = 2.5; @range(0.5,8) // how far ahead collisions are looked for, seconds
    weight_desired: float = 2; @range(0,10) // how much to stay close to the velocity it wants
    weight_current: float = 0.75; @range(0,10) // and to the velocity it has
    weight_side: float = 0.75; @range(0,10) // how much to prefer passing on the right
    weight_time: float = 2.5; @range(0,10) // how much to fear a collision
    rings: s32 = 3; @range(1,6) // speeds sampled between zero and the top speed
    separation: float = 0.8; @range(0,1) // how much of an overlap is undone each pass
    separation_passes: s32 = 2; @range(0,8)
    max_path_requests: s32 = 8; @range(1,256) // paths made per update; the rest wait
    replan_distance: float = 0.75; @range(0,10) // a destination that moves less than this keeps its path
    stuck_time: float = 1.5; @range(0.2,10) // seconds without progress before a new path
    query_extents: Vec3 = .{ 2, 4, 2 }; // how far from the mesh a position or destination may be
}

// One agent. Everything here but the parameters is the crowd's to change.
Nav_Crowd_Agent :: struct {
    active: bool;
    generation: u32;
    params: Nav_Agent_Params;

    position: Vec3; // on the ground
    velocity: Vec3; // how it really moved last update
    desired_velocity: Vec3; // where its path leads
    steered_velocity: Vec3; // what avoidance made of it
    poly: s32;
    status: Nav_Status;

    target: Vec3;
    target_poly: s32;
    has_target: bool;
    need_path: bool;
    partial: bool; // the path stops short of the destination
    corridor: [..] s32;
    corridor_links: [..] s32;
    corners: [3] Nav_Path_Point;
    corner_count: s32;

    mesh_version: u32;
    stuck: float;

    // An off-mesh crossing in progress.
    cross_from: Vec3;
    cross_to: Vec3;
    cross_time: float;
    cross_length: float;
    cross_poly: s32;
    cross_corridor: s32;

    push: Vec3; // overlap resolution of the current pass
}

// A thing agents steer around.
Nav_Obstacle_Shape :: enum u8 {
    CYLINDER;
    BOX;
}

// An obstacle: a cylinder or a box standing on the ground at `position`.
Nav_Crowd_Obstacle :: struct {
    active: bool;
    generation: u32;
    shape: Nav_Obstacle_Shape;
    position: Vec3; // the center of its base
    radius: float = 0.5; // cylinder
    half: Vec2 = .{ 0.5, 0.5 }; // box, half sizes along its own x and z
    yaw: float; // box, radians about the up axis
    height: float = 2;
}

// What the crowd did in its last update, counted rather than timed.
Nav_Crowd_Stats :: struct {
    agents: s32;
    path_requests: s32; // paths made
    waiting: s32; // agents still waiting for a path
    neighbor_checks: s32; // agent pairs looked at by avoidance
    avoidance_samples: s32; // velocities tried
    off_mesh_crossings: s32; // agents on an off-mesh link
}

// Agents and obstacles on one mesh. Make one with `create_crowd`, free it with `close`.
Nav_Crowd :: struct {
    mesh: *Nav_Mesh;
    query: *Nav_Query;
    settings: Nav_Crowd_Settings;
    stats: Nav_Crowd_Stats;
    agents: [..] Nav_Crowd_Agent;
    free_agents: [..] s32;
    obstacles: [..] Nav_Crowd_Obstacle;
    free_obstacles: [..] s32;
    steps: s64;

    // Scratch, reused.
    path: Nav_Path;
    points: [..] Nav_Path_Point;
    grid_start: [..] s32;
    grid_items: [..] s32;
    grid_cell_of: [..] s32;
    grid_min: Vec2;
    grid_cell: float;
    grid_width: s32;
    grid_depth: s32;
    request_cursor: s32;
    ring: [AVOIDANCE_DIRECTIONS] Vec2;
}

// Makes a crowd on a mesh. The mesh must outlive it. The crowd makes its own query on the mesh.
//
// ```jai
// crowd := create_crowd(mesh);
// defer close(crowd);
// agent := add_agent(crowd, .{ 2, 0, 2 }, .{});
// set_target(crowd, agent, .{ 8, 0, 8 });
// for 1..300 update_crowd(crowd, 1.0 / 60);
// ```
create_crowd :: (mesh: *Nav_Mesh, settings := Nav_Crowd_Settings.{}) -> *Nav_Crowd {
    crowd := New(Nav_Crowd);
    crowd.mesh = mesh;
    crowd.query = create_query(mesh);
    crowd.settings = settings;

    for i: 0..AVOIDANCE_DIRECTIONS - 1 {
        s, c := dsincos(cast(float) i * TAU / cast(float) AVOIDANCE_DIRECTIONS);
        crowd.ring[i] = .{ c, s };
    }

    return crowd;
}

// Frees a crowd, its agents and its query (not the mesh).
close :: (crowd: *Nav_Crowd) {
    for *a: crowd.agents {
        array_free(a.corridor);
        array_free(a.corridor_links);
    }

    close(crowd.query);
    free(*crowd.path);
    array_free(crowd.agents);
    array_free(crowd.free_agents);
    array_free(crowd.obstacles);
    array_free(crowd.free_obstacles);
    array_free(crowd.points);
    array_free(crowd.grid_start);
    array_free(crowd.grid_items);
    array_free(crowd.grid_cell_of);
    free(crowd);
}

// Points the crowd at another mesh (a freshly baked one), keeping its agents. They find their
// place on it by themselves at the next update.
set_crowd_mesh :: (crowd: *Nav_Crowd, mesh: *Nav_Mesh) {
    crowd.mesh = mesh;
    crowd.query.mesh = mesh;
    for *a: crowd.agents a.mesh_version = 0;
}

// Puts an agent on the mesh at the point nearest to `position`. Returns its handle, or an invalid
// one (`index` -1) when the mesh is not within `query_extents` of the position.
add_agent :: (crowd: *Nav_Crowd, position: Vec3, params := Nav_Agent_Params.{}) -> Nav_Agent_Id {
    poly, point := nearest_poly(crowd.mesh, position, crowd.settings.query_extents, params.filter.allowed);
    if poly < 0 return .{};

    index: s32;

    if crowd.free_agents.count > 0 {
        index = crowd.free_agents[crowd.free_agents.count - 1];
        crowd.free_agents.count -= 1;
    } else {
        index = cast(s32) crowd.agents.count;
        agent: Nav_Crowd_Agent;

        array_reserve(*agent.corridor, MAX_CORRIDOR);
        array_reserve(*agent.corridor_links, MAX_CORRIDOR);
        array_add(*crowd.agents, agent);
    }

    a := *crowd.agents[index];
    corridor := a.corridor;
    links := a.corridor_links;
    generation := a.generation + 1;

    a.* = .{};
    a.corridor = corridor;
    a.corridor_links = links;
    a.corridor.count = 0;
    a.corridor_links.count = 0;
    a.active = true;
    a.generation = generation;
    a.params = params;
    a.position = point;
    a.poly = poly;
    a.target_poly = -1;
    a.status = .IDLE;
    a.mesh_version = crowd.mesh.version;

    return .{ index, generation };
}

// Removes an agent.
remove_agent :: (crowd: *Nav_Crowd, id: Nav_Agent_Id) {
    a := get_agent(crowd, id);
    if !a return;

    a.active = false;
    array_add(*crowd.free_agents, id.index);
}

// The agent a handle names, or null if it was removed. The pointer stays valid until the next
// `add_agent`.
get_agent :: (crowd: *Nav_Crowd, id: Nav_Agent_Id) -> *Nav_Crowd_Agent {
    if id.index < 0 || id.index >= crowd.agents.count return null;
    a := *crowd.agents[id.index];
    if !a.active || a.generation != id.generation return null;
    return a;
}

// Sends an agent to the point on the mesh nearest to `point`. Calling it again with a point that
// moved a little keeps the agent's path and only moves its end; a point that moved far, or into
// another polygon of the path, makes a new path (which waits its turn when many are asked for).
// Returns false when the point is not within `query_extents` of the mesh.
set_target :: (crowd: *Nav_Crowd, id: Nav_Agent_Id, point: Vec3) -> bool {
    a := get_agent(crowd, id);
    if !a return false;

    poly, snapped := nearest_poly(crowd.mesh, point, crowd.settings.query_extents, a.params.filter.allowed);
    if poly < 0 return false;

    near := a.has_target && !a.need_path && a.corridor.count > 0 && a.corridor[a.corridor.count - 1] == poly
            && !a.partial && distance(a.target, snapped) < crowd.settings.replan_distance;

    a.target = snapped;
    a.target_poly = poly;
    a.has_target = true;

    if !near {
        a.need_path = true;
        if a.status != .OFF_MESH a.status = .PENDING;
    } else if a.status == .ARRIVED {
        a.status = .MOVING;
    }

    return true;
}

// Stops an agent and forgets its destination.
clear_target :: (crowd: *Nav_Crowd, id: Nav_Agent_Id) {
    a := get_agent(crowd, id);
    if !a return;

    a.has_target = false;
    a.need_path = false;
    a.corridor.count = 0;
    a.corridor_links.count = 0;
    a.corner_count = 0;
    if a.status != .OFF_MESH a.status = .IDLE;
}

// Puts an agent at the mesh point nearest to `position` (it keeps its destination and finds a new
// path). Returns false when there is no mesh near.
teleport_agent :: (crowd: *Nav_Crowd, id: Nav_Agent_Id, position: Vec3) -> bool {
    a := get_agent(crowd, id);
    if !a return false;

    poly, point := nearest_poly(crowd.mesh, position, crowd.settings.query_extents, a.params.filter.allowed);
    if poly < 0 return false;

    a.position = point;
    a.poly = poly;
    a.velocity = .{};
    a.corridor.count = 0;
    a.corridor_links.count = 0;
    a.need_path = a.has_target;
    if a.has_target a.status = .PENDING;
    else a.status = .IDLE;

    return true;
}

// Tells the crowd where an agent really is, for an agent that something else moves (a physics
// character, say): it stands at the mesh point nearest to `position` and keeps its path, speed and
// destination. Returns false when there is no mesh near.
place_agent :: (crowd: *Nav_Crowd, id: Nav_Agent_Id, position: Vec3) -> bool {
    a := get_agent(crowd, id);
    if !a return false;

    poly, point := nearest_poly(crowd.mesh, position, crowd.settings.query_extents, a.params.filter.allowed);
    if poly < 0 return false;

    a.position = point;
    a.poly = poly;

    return true;
}

// Adds an obstacle that agents steer around (they are not baked into the mesh, so the mesh does not
// change; an agent never planned around one, it only avoids it on the way). Returns its handle.
add_obstacle :: (crowd: *Nav_Crowd, obstacle: Nav_Crowd_Obstacle) -> Nav_Obstacle_Id {
    index: s32;

    if crowd.free_obstacles.count > 0 {
        index = crowd.free_obstacles[crowd.free_obstacles.count - 1];
        crowd.free_obstacles.count -= 1;
    } else {
        index = cast(s32) crowd.obstacles.count;
        array_add(*crowd.obstacles, .{});
    }

    generation := crowd.obstacles[index].generation + 1;

    crowd.obstacles[index] = obstacle;
    crowd.obstacles[index].active = true;
    crowd.obstacles[index].generation = generation;

    return .{ index, generation };
}

// The obstacle a handle names, or null.
get_obstacle :: (crowd: *Nav_Crowd, id: Nav_Obstacle_Id) -> *Nav_Crowd_Obstacle {
    if id.index < 0 || id.index >= crowd.obstacles.count return null;
    o := *crowd.obstacles[id.index];
    if !o.active || o.generation != id.generation return null;
    return o;
}

// Removes an obstacle.
remove_obstacle :: (crowd: *Nav_Crowd, id: Nav_Obstacle_Id) {
    o := get_obstacle(crowd, id);
    if !o return;

    o.active = false;
    array_add(*crowd.free_obstacles, id.index);
}

// Moves every agent by `dt` seconds: new paths, steering, avoidance, movement, separation. Use a
// fixed `dt` for identical results from the same input. After warm-up it allocates nothing.
update_crowd :: (crowd: *Nav_Crowd, dt: float) {
    crowd.stats = .{};
    crowd.steps += 1;
    mesh := crowd.mesh;
    settings := *crowd.settings;

    for *a, i: crowd.agents {
        if !a.active continue;
        crowd.stats.agents += 1;
        if a.mesh_version != mesh.version relocate_agent(crowd, a);
    }

    // Paths, a few per update, taking turns so that none waits forever.
    count := cast(s32) crowd.agents.count;
    served: s32 = 0;

    for k: 0..count - 1 {
        index := (crowd.request_cursor + cast(s32) k) % count;
        a := *crowd.agents[index];

        if !a.active || !a.need_path || a.status == .OFF_MESH || a.status == .LOST continue;

        if served >= settings.max_path_requests {
            crowd.stats.waiting += 1;
            continue;
        }

        plan_path(crowd, a);
        served += 1;
    }

    crowd.stats.path_requests = served;
    if count > 0 crowd.request_cursor = (crowd.request_cursor + 1) % count;

    build_grid(crowd);

    // Steering.
    for *a, i: crowd.agents {
        if !a.active continue;

        if a.status == .OFF_MESH {
            crowd.stats.off_mesh_crossings += 1;
            continue;
        }

        steer_agent(crowd, a, dt);
    }

    for *a, i: crowd.agents {
        if !a.active || a.status == .OFF_MESH continue;

        a.steered_velocity = a.desired_velocity;
        if a.params.avoid && (a.desired_velocity.x != 0 || a.desired_velocity.z != 0) {
            a.steered_velocity = avoid(crowd, cast(s32) i, a);
        }
    }

    // Movement.
    for *a: crowd.agents {
        if !a.active continue;

        if a.status == .OFF_MESH {
            cross_off_mesh(crowd, a, dt);
            continue;
        }

        if a.status == .LOST continue;

        move_agent(crowd, a, dt);
    }

    // Keeping apart.
    for 1..settings.separation_passes {
        build_grid(crowd);
        separate(crowd);
    }

    for *a: crowd.agents {
        if !a.active || a.status == .OFF_MESH || a.status == .LOST continue;
        arrive_or_stall(crowd, a, dt);
    }
}

// A 64-bit hash of every agent's place, speed, polygon and status, in index order. Two crowds that
// ran the same input have the same hash at every step.
crowd_hash :: (crowd: *Nav_Crowd) -> u64 {
    h: u64 = 0xcbf29ce484222325;

    for *a, i: crowd.agents {
        if !a.active continue;

        hash_u32(*h, cast(u32) i);
        hash_u32(*h, a.generation);
        hash_vec(*h, a.position);
        hash_vec(*h, a.velocity);
        hash_s32(*h, a.poly);
        hash_u32(*h, cast(u32) a.status);
        hash_u32(*h, cast(u32) a.corridor.count);
    }

    return h;
}

#scope_module

// Finds an agent's place on the mesh again after the mesh changed.
relocate_agent :: (crowd: *Nav_Crowd, a: *Nav_Crowd_Agent) {
    a.mesh_version = crowd.mesh.version;
    a.corridor.count = 0;
    a.corridor_links.count = 0;
    a.corner_count = 0;

    if a.status == .OFF_MESH return;

    poly, point := nearest_poly(crowd.mesh, a.position, crowd.settings.query_extents, a.params.filter.allowed);
    if poly < 0 {
        a.poly = -1;
        a.status = .LOST;
        return;
    }

    a.poly = poly;
    a.position = point;

    if a.has_target {
        tpoly, tpoint := nearest_poly(crowd.mesh, a.target, crowd.settings.query_extents, a.params.filter.allowed);
        if tpoly >= 0 {
            a.target = tpoint;
            a.target_poly = tpoly;
            a.need_path = true;
            a.status = .PENDING;

            return;
        }

        a.has_target = false;
    }

    a.need_path = false;
    a.status = .IDLE;
}

// Makes an agent's path to its destination.
plan_path :: (crowd: *Nav_Crowd, a: *Nav_Crowd_Agent) {
    a.need_path = false;
    a.corner_count = 0;
    a.stuck = 0;

    if !a.has_target {
        a.status = .IDLE;
        return;
    }

    find_path(crowd.query, a.poly, a.target_poly, a.position, a.target, *a.params.filter, *crowd.path);
    path := *crowd.path;

    if path.status == .FAILED {
        a.corridor.count = 0;
        a.corridor_links.count = 0;
        a.status = .UNREACHABLE;
        return;
    }

    count := min(path.polys.count, MAX_CORRIDOR);

    a.corridor.count = 0;
    a.corridor_links.count = 0;

    for i: 0..count - 1 {
        array_add(*a.corridor, path.polys[i]);
        if i + 1 < count array_add(*a.corridor_links, path.links[i]);
    }

    a.partial = path.status == .PARTIAL || count < path.polys.count;
    a.status = .MOVING;
}

// Drops the polygons of the path that the agent has passed. Returns false if the agent is no longer
// on its path.
trim_corridor :: (a: *Nav_Crowd_Agent) -> bool {
    found := -1;

    for i: 0..min(a.corridor.count, 24) - 1 if a.corridor[i] == a.poly {
        found = i;
        break;
    }

    if found < 0 return false;

    if found > 0 {
        remaining := a.corridor.count - found;
        for i: 0..remaining - 1 a.corridor[i] = a.corridor[i + found];
        for i: 0..remaining - 2 a.corridor_links[i] = a.corridor_links[i + found];

        a.corridor.count = remaining;
        a.corridor_links.count = max(remaining - 1, 0);
    }

    return true;
}

// Works out where an agent wants to go: its path's next corners and the velocity toward them.
steer_agent :: (crowd: *Nav_Crowd, a: *Nav_Crowd_Agent, dt: float) {
    a.desired_velocity = .{};
    a.corner_count = 0;

    if a.status != .MOVING && a.status != .PENDING return;
    if !a.has_target || a.need_path || a.corridor.count == 0 return;

    if !trim_corridor(a) {
        a.need_path = true;
        a.status = .PENDING;
        return;
    }

    path: Nav_Path;
    path.polys = a.corridor;
    path.links = a.corridor_links;
    last_poly := a.corridor[a.corridor.count - 1];
    end := a.target;

    if a.partial end, _ = closest_point_on_poly(crowd.mesh, last_poly, a.target);

    find_straight_path(crowd.query, path, a.position, end, *crowd.points, 3);
    a.corner_count = cast(s32) min(crowd.points.count, 3);
    memcpy(a.corners.data, crowd.points.data, a.corner_count * size_of(Nav_Path_Point));
    if a.corner_count < 2 return;

    // Corner 0 is where the agent is; steer toward the next one.
    next := a.corners[1];

    if next.flags & .OFF_MESH_START && distance_xz(a.position, next.position) <= a.params.radius + 0.25 {
        begin_crossing(crowd, a);
        return;
    }

    dx := next.position.x - a.position.x;
    dz := next.position.z - a.position.z;
    length := sqrt(dx * dx + dz * dz);

    if length < 0.000001 return;

    // Near a bend, look at the corner after it, so that the walk is rounded.
    dir_x := dx / length;
    dir_z := dz / length;

    if a.corner_count > 2 && !(next.flags & .OFF_MESH_START) && length < a.params.radius * 3 {
        n2 := a.corners[2];
        ex := n2.position.x - a.position.x;
        ez := n2.position.z - a.position.z;
        el := sqrt(ex * ex + ez * ez);

        if el > 0.001 {
            sx := dx - ex / el * length * 0.5;
            sz := dz - ez / el * length * 0.5;
            sl := sqrt(sx * sx + sz * sz);

            if sl > 0.000001 {
                dir_x = sx / sl;
                dir_z = sz / sl;
            }
        }
    }

    // Slow down on the last stretch.
    speed := a.params.max_speed;
    remaining := distance_remaining(a);

    if remaining >= 0 {
        zone := max(a.params.radius * 3, 0.5);
        speed *= clamp((remaining - a.params.stopping_distance * 0.5) / zone, 0.15, 1);
    }

    a.desired_velocity = .{ dir_x * speed, 0, dir_z * speed };
}

// How far the agent still has to walk along its next corners, or -1 if the end is further than
// they show.
distance_remaining :: (a: *Nav_Crowd_Agent) -> float {
    total: float = 0;

    for i: 1..a.corner_count - 1 {
        total += distance_xz(a.corners[i - 1].position, a.corners[i].position);
        if a.corners[i].flags & .END return total;
    }

    return -1;
}

// Distance on the ground plane.
distance_xz :: inline (a: Vec3, b: Vec3) -> float {
    dx := b.x - a.x;
    dz := b.z - a.z;
    return sqrt(dx * dx + dz * dz);
}

// Starts crossing the off-mesh link that is the agent's next corner.
begin_crossing :: (crowd: *Nav_Crowd, a: *Nav_Crowd_Agent) {
    takeoff := a.corners[1];
    link := crowd.mesh.links[takeoff.link];

    a.cross_to = link.b;
    a.cross_poly = link.to;

    a.cross_from = a.position;
    a.cross_length = distance(a.cross_from, a.cross_to);
    a.cross_time = 0;
    a.cross_corridor = takeoff.index;
    a.status = .OFF_MESH;
    a.desired_velocity = .{};
    a.steered_velocity = .{};
}

// Moves an agent along its off-mesh crossing.
cross_off_mesh :: (crowd: *Nav_Crowd, a: *Nav_Crowd_Agent, dt: float) {
    speed := max(a.params.max_speed, 0.1);
    duration := max(a.cross_length / speed, dt);

    a.cross_time += dt;
    t := min(a.cross_time / duration, 1);

    a.position = mix(a.cross_from, a.cross_to, t);
    a.position.y += 4 * t * (1 - t) * min(a.cross_length * 0.25, 1);
    a.velocity = (a.cross_to - a.cross_from) * (1 / duration);

    if t < 1 return;

    a.position = a.cross_to;
    a.poly = a.cross_poly;
    a.velocity = .{};

    // The path continues after the polygon the agent landed on.
    keep_from := a.cross_corridor + 1;
    if keep_from < a.corridor.count && a.corridor[keep_from] == a.poly {
        remaining := a.corridor.count - keep_from;
        for i: 0..remaining - 1 a.corridor[i] = a.corridor[i + keep_from];
        for i: 0..remaining - 2 a.corridor_links[i] = a.corridor_links[i + keep_from];

        a.corridor.count = remaining;
        a.corridor_links.count = max(remaining - 1, 0);
        a.status = .MOVING;
    } else {
        a.corridor.count = 0;
        a.corridor_links.count = 0;
        a.need_path = a.has_target;
        a.status = ifx a.has_target then Nav_Status.PENDING else .IDLE;
    }
}

// Accelerates an agent toward its steered velocity and moves it over the surface.
move_agent :: (crowd: *Nav_Crowd, a: *Nav_Crowd_Agent, dt: float) {
    wanted := a.steered_velocity;
    dvx := wanted.x - a.velocity.x;
    dvz := wanted.z - a.velocity.z;
    change := sqrt(dvx * dvx + dvz * dvz);
    limit := a.params.max_acceleration * dt;

    vx := a.velocity.x + dvx;
    vz := a.velocity.z + dvz;

    if change > limit && change > 0 {
        vx = a.velocity.x + dvx / change * limit;
        vz = a.velocity.z + dvz / change * limit;
    }

    before := a.position;
    target := Vec3.{ a.position.x + vx * dt, a.position.y, a.position.z + vz * dt };

    a.position, a.poly = move_on_surface(crowd.query, a.poly, a.position, target, *a.params.filter);

    // The velocity is what really happened, so that walls stop agents.
    inv := 1 / dt;

    a.velocity = .{ (a.position.x - before.x) * inv, 0, (a.position.z - before.z) * inv };
}

// Builds the grid that finds the agents near a point.
build_grid :: (crowd: *Nav_Crowd) {
    count := crowd.agents.count;

    array_resize(*crowd.grid_cell_of, count);

    lo := Vec2.{ FLOAT_MAX, FLOAT_MAX };
    hi := Vec2.{ -FLOAT_MAX, -FLOAT_MAX };
    any := false;

    for *a: crowd.agents {
        if !a.active continue;
        any = true;
        lo = .{ min(lo.x, a.position.x), min(lo.y, a.position.z) };
        hi = .{ max(hi.x, a.position.x), max(hi.y, a.position.z) };
    }

    crowd.grid_width = 0;
    crowd.grid_depth = 0;
    if !any return;

    cell := max(crowd.settings.neighbor_range, 0.5);
    while ((hi.x - lo.x) / cell + 1) * ((hi.y - lo.y) / cell + 1) > 16384 cell *= 2;

    crowd.grid_cell = cell;
    crowd.grid_min = lo;
    crowd.grid_width = cast(s32) floor((hi.x - lo.x) / cell) + 1;
    crowd.grid_depth = cast(s32) floor((hi.y - lo.y) / cell) + 1;
    cells := crowd.grid_width * crowd.grid_depth;

    array_resize(*crowd.grid_start, cells + 1);
    for i: 0..cells crowd.grid_start[i] = 0;

    for *a, i: crowd.agents {
        if !a.active {
            crowd.grid_cell_of[i] = -1;
            continue;
        }

        c := grid_cell_at(crowd, a.position);

        crowd.grid_cell_of[i] = c;
        crowd.grid_start[c] += 1;
    }

    sum: s32 = 0;

    for i: 0..cells {
        n := crowd.grid_start[i];
        crowd.grid_start[i] = sum;
        sum += n;
    }

    array_resize(*crowd.grid_items, sum);
    // Fill with a cursor kept in the item order: agents are placed in index order.
    cursor: [..] s32;

    defer array_free(cursor);
    for i: 0..cells - 1 array_add(*cursor, crowd.grid_start[i]);

    for i: 0..count - 1 {
        c := crowd.grid_cell_of[i];
        if c < 0 continue;
        crowd.grid_items[cursor[c]] = cast(s32) i;
        cursor[c] += 1;
    }
}

// The grid cell a point is in.
grid_cell_at :: (crowd: *Nav_Crowd, p: Vec3) -> s32 {
    x := clamp(cast(s32) floor((p.x - crowd.grid_min.x) / crowd.grid_cell), 0, crowd.grid_width - 1);
    z := clamp(cast(s32) floor((p.z - crowd.grid_min.y) / crowd.grid_cell), 0, crowd.grid_depth - 1);
    return x + z * crowd.grid_width;
}

// A neighbor found for an agent.
Neighbor :: struct {
    index: s32;
    distance2: float;
}

// Finds the nearest other agents within the neighbor range, nearest first, ties by index.
find_neighbors :: (crowd: *Nav_Crowd, self: s32, out: *[MAX_NEIGHBORS] Neighbor, range: float) -> s32 {
    a := *crowd.agents[self];
    count: s32 = 0;

    if crowd.grid_width == 0 return 0;

    cell := crowd.grid_cell_of[self];
    cx := cell % crowd.grid_width;
    cz := cell / crowd.grid_width;
    range2 := range * range;

    for z: max(0, cz - 1)..min(crowd.grid_depth - 1, cz + 1) for x : max(0, cx - 1)..min(crowd.grid_width - 1, cx + 1) {
        c := x + z * crowd.grid_width;

        for k: crowd.grid_start[c]..crowd.grid_start[c + 1] - 1 {
            other_index := crowd.grid_items[k];
            if other_index == self continue;

            other := *crowd.agents[other_index];

            dx := other.position.x - a.position.x;
            dz := other.position.z - a.position.z;
            d2 := dx * dx + dz * dz;

            crowd.stats.neighbor_checks += 1;
            if d2 > range2 continue;
            if abs(other.position.y - a.position.y) > max(a.params.height, other.params.height) continue;

            // Insert in order, keeping the nearest MAX_NEIGHBORS.
            at := count;
            while at > 0 && (out.*[at - 1].distance2 > d2 || (out.*[at - 1].distance2 == d2 && out.*[at - 1].index > other_index)) at -= 1;
            if at >= MAX_NEIGHBORS continue;

            j := min(count, MAX_NEIGHBORS - 1);

            while j > at {
                out.*[j] = out.*[j - 1];
                j -= 1;
            }

            out.*[at] = .{ other_index, d2 };
            count = min(count + 1, MAX_NEIGHBORS);
        }
    }

    return count;
}

// How long until a point moving at `v` (relative to the other, which is at `p`) touches a circle
// of radius `r` around the other: the time, or a huge number for never.
time_to_collide :: (px: float, pz: float, vx: float, vz: float, r: float) -> float {
    never :: 1.0e30;
    c := px * px + pz * pz - r * r;
    b := px * vx + pz * vz;

    // Already touching: a collision only if still closing in.
    if c < 0 return ifx b > 0 then 0.0 else never;

    a := vx * vx + vz * vz;
    if a < 0.000001 || b <= 0 return never;

    disc := b * b - a * c;
    if disc < 0 return never;

    return (b - sqrt(disc)) / a;
}

// How long until moving at (vx, vz) runs into the box, grown by `grow`, around the point (px, pz)
// relative to the agent: the time, or a huge number for never.
time_to_hit_box :: (o: *Nav_Crowd_Obstacle, px: float, pz: float, vx: float, vz: float, grow: float) -> float {
    never :: 1.0e30;
    s, c := dsincos(o.yaw);

    // The agent in the box's frame: its position (the box is at (px, pz) from the agent) and velocity.
    lx := -(px * c + pz * s);
    lz := -(-px * s + pz * c);
    wx := vx * c + vz * s;
    wz := -vx * s + vz * c;
    hx := o.half.x + grow;
    hz := o.half.y + grow;

    if abs(lx) <= hx && abs(lz) <= hz return ifx wx * -lx + wz * -lz > 0 then 0.0 else never;

    t_in: float = 0;
    t_out: float = never;

    // Slab per axis.
    for axis: 0..1 {
        pos := ifx axis == 0 then lx else lz;
        vel := ifx axis == 0 then wx else wz;
        half := ifx axis == 0 then hx else hz;

        if abs(vel) < 0.000001 {
            if abs(pos) > half return never;
            continue;
        }

        t1 := (-half - pos) / vel;
        t2 := (half - pos) / vel;

        t_in = max(t_in, min(t1, t2));
        t_out = min(t_out, max(t1, t2));
        if t_in > t_out return never;
    }

    return ifx t_out < 0 then never else t_in;
}

// Picks the velocity an agent takes: the sampled one with the lowest penalty for straying from
// what it wants and for running into neighbors or obstacles soon.
avoid :: (crowd: *Nav_Crowd, self: s32, a: *Nav_Crowd_Agent) -> Vec3 {
    settings := *crowd.settings;
    vmax := max(a.params.max_speed, 0.001);
    desired := a.desired_velocity;
    speed := sqrt(desired.x * desired.x + desired.z * desired.z);

    neighbors: [MAX_NEIGHBORS] Neighbor;
    near_count := find_neighbors(crowd, self, *neighbors, settings.neighbor_range);

    // Obstacles within range.
    near_obstacles: [MAX_NEAR_OBSTACLES] s32;
    obstacle_count: s32 = 0;

    for *o, oi: crowd.obstacles {
        if !o.active || obstacle_count >= MAX_NEAR_OBSTACLES continue;
        if o.position.y > a.position.y + a.params.height || o.position.y + o.height < a.position.y continue;

        reach := ifx o.shape == .CYLINDER then o.radius else sqrt(o.half.x * o.half.x + o.half.y * o.half.y);
        dx := o.position.x - a.position.x;
        dz := o.position.z - a.position.z;
        limit := reach + a.params.radius + settings.neighbor_range;

        if dx * dx + dz * dz > limit * limit continue;

        near_obstacles[obstacle_count] = cast(s32) oi;
        obstacle_count += 1;
    }

    if near_count == 0 && obstacle_count == 0 return desired;

    dir_x := desired.x / speed;
    dir_z := desired.z / speed;

    best := Vec3.{};
    best_penalty := FLOAT_MAX;
    horizon := settings.horizon_time;

    // Samples: the wanted velocity, then rings turned toward where it wants to go. Standing still is
    // not among them: it would always beat going around something.
    total := 1 + settings.rings * AVOIDANCE_DIRECTIONS;

    for sample: 0..total - 1 {
        vx: float;
        vz: float;

        if sample == 0 {
            vx = desired.x;
            vz = desired.z;
        } else {
            k := sample - 1;
            ring := k / AVOIDANCE_DIRECTIONS + 1;
            dir := crowd.ring[k % AVOIDANCE_DIRECTIONS];
            r := vmax * cast(float) ring / cast(float) settings.rings;

            // The ring's directions in the frame of the wanted direction.
            vx = (dir.x * dir_x - dir.y * dir_z) * r;
            vz = (dir.x * dir_z + dir.y * dir_x) * r;
        }

        crowd.stats.avoidance_samples += 1;

        // How soon would this velocity hit something?
        earliest := horizon;

        for n: 0..near_count - 1 {
            other := *crowd.agents[neighbors[n].index];
            px := other.position.x - a.position.x;
            pz := other.position.z - a.position.z;
            // Both are assumed to give way a little: the velocity relative to the other counts double.
            rvx := vx * 2 - a.velocity.x - other.velocity.x;
            rvz := vz * 2 - a.velocity.z - other.velocity.z;
            t := time_to_collide(px, pz, rvx, rvz, a.params.radius + other.params.radius);

            earliest = min(earliest, t);
        }

        for k: 0..obstacle_count - 1 {
            o := *crowd.obstacles[near_obstacles[k]];
            px := o.position.x - a.position.x;
            pz := o.position.z - a.position.z;
            t: float;

            if o.shape == .CYLINDER t = time_to_collide(px, pz, vx, vz, o.radius + a.params.radius);
            else t = time_to_hit_box(o, px, pz, vx, vz, a.params.radius);

            earliest = min(earliest, t);
        }

        dvx := vx - desired.x;
        dvz := vz - desired.z;
        cvx := vx - a.velocity.x;
        cvz := vz - a.velocity.z;
        side := max(0, (dir_x * vz - dir_z * vx) / vmax);

        penalty := settings.weight_desired * sqrt(dvx * dvx + dvz * dvz) / vmax
                 + settings.weight_current * sqrt(cvx * cvx + cvz * cvz) / vmax
                 + settings.weight_side * side
                 + settings.weight_time / (0.1 + earliest / horizon);

        if penalty < best_penalty {
            best_penalty = penalty;
            best = .{ vx, 0, vz };
        }
    }

    return best;
}

// Pushes overlapping agents apart, and agents out of obstacles.
separate :: (crowd: *Nav_Crowd) {
    settings := *crowd.settings;

    for *a, i: crowd.agents {
        if !a.active {
            continue;
        }

        a.push = .{};
        if a.status == .OFF_MESH || a.status == .LOST continue;

        weight: float = 0;
        neighbors: [MAX_NEIGHBORS] Neighbor;
        count := find_neighbors(crowd, cast(s32) i, *neighbors, a.params.radius * 4 + 1);

        for n: 0..count - 1 {
            other := *crowd.agents[neighbors[n].index];
            if other.status == .OFF_MESH continue;

            dx := a.position.x - other.position.x;
            dz := a.position.z - other.position.z;
            d2 := dx * dx + dz * dz;
            reach := a.params.radius + other.params.radius;

            if d2 >= reach * reach continue;

            d := sqrt(d2);
            if d < 0.0001 {
                // Exactly on top of each other: split by index, which is the same every run.
                dx = ifx i < neighbors[n].index then 1.0 else -1.0;
                dz = 0;
                d = 1;
            }

            overlap := (reach - sqrt(d2)) * 0.5 * settings.separation;

            a.push.x += dx / d * overlap;
            a.push.z += dz / d * overlap;
            weight += 1;
        }

        // Out of obstacles.
        for *o: crowd.obstacles {
            if !o.active continue;
            if o.position.y > a.position.y + a.params.height || o.position.y + o.height < a.position.y continue;

            dx := a.position.x - o.position.x;
            dz := a.position.z - o.position.z;

            if o.shape == .CYLINDER {
                reach := o.radius + a.params.radius;
                d2 := dx * dx + dz * dz;

                if d2 >= reach * reach continue;

                d := sqrt(d2);
                if d < 0.0001 {
                    dx = 1;
                    dz = 0;
                    d = 1;
                }

                push := (reach - sqrt(d2)) * settings.separation;

                a.push.x += dx / d * push;
                a.push.z += dz / d * push;
                weight += 1;
            } else {
                s, c := dsincos(o.yaw);
                lx := dx * c + dz * s;
                lz := -dx * s + dz * c;
                hx := o.half.x + a.params.radius;
                hz := o.half.y + a.params.radius;

                if abs(lx) >= hx || abs(lz) >= hz continue;

                // Out through the nearest face.
                px := hx - abs(lx);
                pz := hz - abs(lz);
                mx: float = 0;
                mz: float = 0;

                if px < pz mx = ifx lx < 0 then -px else px;
                else mz = ifx lz < 0 then -pz else pz;

                a.push.x += (mx * c - mz * s) * settings.separation;
                a.push.z += (mx * s + mz * c) * settings.separation;
                weight += 1;
            }
        }

        if weight > 0 {
            a.push.x /= weight;
            a.push.z /= weight;
        }
    }

    for *a: crowd.agents {
        if !a.active || a.status == .OFF_MESH || a.status == .LOST continue;
        if a.push.x == 0 && a.push.z == 0 continue;

        target := Vec3.{ a.position.x + a.push.x, a.position.y, a.position.z + a.push.z };
        a.position, a.poly = move_on_surface(crowd.query, a.poly, a.position, target, *a.params.filter);
    }
}

// Decides whether an agent has arrived, cannot go on, or just waits in traffic.
arrive_or_stall :: (crowd: *Nav_Crowd, a: *Nav_Crowd_Agent, dt: float) {
    if a.status != .MOVING return;

    // Where its path ends: its destination, or the nearest the path comes to it.
    end := a.target;
    if a.corridor.count > 0 && a.partial end, _ = closest_point_on_poly(crowd.mesh, a.corridor[a.corridor.count - 1], a.target);

    on_last := a.corridor.count == 1;
    close_by := distance_xz(a.position, end);

    if on_last && close_by <= a.params.stopping_distance {
        a.status = ifx a.partial then Nav_Status.UNREACHABLE else .ARRIVED;
        a.has_target = a.partial;
        a.velocity = .{};
        a.desired_velocity = .{};
        a.stuck = 0;

        return;
    }

    // Not getting anywhere: near the end that is crowding (it has arrived); elsewhere, a new path.
    speed := sqrt(a.velocity.x * a.velocity.x + a.velocity.z * a.velocity.z);
    if speed < a.params.max_speed * 0.1 a.stuck += dt;
    else a.stuck = 0;

    if a.stuck >= crowd.settings.stuck_time {
        a.stuck = 0;

        if on_last && close_by <= a.params.radius * 4 + a.params.stopping_distance {
            a.status = ifx a.partial then Nav_Status.UNREACHABLE else .ARRIVED;
            a.has_target = a.partial;
            a.velocity = .{};
        } else {
            a.need_path = true;
            a.status = .PENDING;
        }
    }
}
