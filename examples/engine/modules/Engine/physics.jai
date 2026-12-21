// Physics in the engine: the `Physics` module's world, driven by components.
//
// Give an entity `Transform`, `Rigid_Body` and `Collider` and it becomes a body; remove one of them,
// or despawn the entity, and the body goes. Call `enable_physics` once:
//
// ```jai,no_run
// game := create_game(.{ window = false, threads = 0 });
// enable_physics(game);
// spawn_with(*game.world, Transform.{}, Rigid_Body.{ kind = .STATIC }, Collider.{ size = Vec3.{ 20, 1, 20 } });
// ball := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 4, 0 } }, Rigid_Body.{}, Collider.{ shape = .SPHERE });
// for 1..120 tick(game, 1.0 / 60);
// for collision_events(game) if it.kind == .BEGIN log("% touched %", it.a, it.b);
// hit := raycast(game, Vec3.{ 0, 10, 0 }, Vec3.{ 0, -1, 0 }, 100);
// ```
//
// How it runs, per frame:
// - FIXED_UPDATE (order 90): characters move. FIXED_UPDATE (order 100, after gameplay systems at 0):
//   bodies are created and removed to match the components, edits to `Transform` are pushed in
//   (a dynamic or static body is teleported; a kinematic body is moved by velocity so that it pushes
//   others), then the world takes one fixed step and its events are collected.
// - UPDATE (order -100): dynamic bodies' `Transform` is written back, interpolated by `game.time.alpha`
//   between the last two fixed steps when `Physics_Service.interpolate` is set. The simulation itself
//   is never interpolated; `body_position` and `physics_hash` see the exact state.
// - POST_UPDATE: debug lines, when `Physics_Service.debug_flags` is not empty.
//
// Entities with a body should be roots (no `Parent`): the body's pose is the entity's `Transform`.
// Everything a slider in the editor needs is in `physics_settings(game)`, a `Physics_Settings`
// whose members carry `@range` notes.

Phys :: #import,dir "../Physics";

// What happened between two entities.
Collision_Kind :: enum u8 {
    BEGIN; // they started touching
    STAY; // they still touch (only when `report_stay_events` is on)
    END; // they stopped touching
    TRIGGER_ENTER; // one is a sensor and the other entered it
    TRIGGER_EXIT;
}

// One collision or trigger event. `normal` points from `a` to `b`.
Collision_Event :: struct {
    kind: Collision_Kind;
    a: Entity;
    b: Entity;
    point: Vec3;
    normal: Vec3;
    impulse: float;
}

// Which bodies a gameplay query may hit.
Physics_Filter :: struct {
    mask: u32 = 0xFFFF_FFFF; // hits bodies whose `Rigid_Body.layer` is in the mask
    ignore: Entity; // never hits this entity
    include_sensors: bool;
}

// What a ray found.
Physics_Hit :: struct {
    hit: bool;
    entity: Entity;
    point: Vec3;
    normal: Vec3;
    distance: float;
}

// A character the physics world moves for you: a capsule whose center is the entity's `Transform`.
// Set `desired` (meters per second, usually horizontal) from input; the controller adds gravity,
// slides along walls, steps up small ledges and stays on the ground. It is not a body, so other
// bodies do not see it, but it pushes dynamic ones.
Character_Controller :: struct {
    radius: float = 0.3; @range(0.05,5)
    height: float = 1.8; @range(0.2,10) // in all, caps included
    max_slope: float = 0.8; @range(0,1.5) // steepest walkable ground, radians
    step_height: float = 0.35; @range(0,2)
    push_strength: float = 1; @range(0,10)
    gravity_scale: float = 1; @range(0,5)
    mask: u32 = 0xFFFF_FFFF;
    desired: Vec3; // the velocity to walk at, set by gameplay
    velocity: Vec3; // how it really moved last step (read only)
    grounded: bool; // standing on walkable ground (read only)
    vertical_speed: float; @hidden // falling speed, kept between steps
    ready: bool; @hidden
    state: Phys.Character; @hidden
}

// Per-body bookkeeping, indexed by the body's slot.
Body_Link :: struct {
    entity: Entity;
    generation: u32; // of the body occupying the slot
    prev_position: Vec3;
    prev_rotation: Quat;
    position: Vec3;
    rotation: Quat;
    last_position: Vec3; // the transform last written to or pushed from the entity
    last_rotation: Quat;
    body: Rigid_Body; // as made, to notice edits
    collider: Collider;
    scale: Vec3;
}

// The motion of a body that is being rebuilt, so that it keeps moving.
Rebuild_Motion :: struct {
    entity: Entity;
    velocity: Vec3;
    spin: Vec3;
}

// A shape made for a collider; shapes are shared between bodies with equal colliders.
Shape_Entry :: struct {
    shape: Collider_Shape;
    size: Vec3;
    radius: float;
    height: float;
    mesh: Mesh_Handle;
    offset: Vec3;
    scale: Vec3;
    id: Phys.Shape_Id;
}

// The physics world and everything that ties it to the game. Find it with `physics(game)`.
Physics_Service :: struct {
    world: *Phys.Physics_World;
    links: [..] Body_Link;
    shapes: [..] Shape_Entry;
    events: [..] Collision_Event; // this frame's events, oldest first
    step_events_start: s64; // where the last fixed step's events begin
    events_frame: s64;
    lines: [..] Phys.Physics_Line;
    scratch: [..] Phys.Body_Id;
    scratch_hits: [..] Phys.Ray_Hit;
    rebuilds: [..] Rebuild_Motion;
    scratch_vertices: [..] Vec3;
    scratch_indices: [..] s32;
    debug_flags: Phys.Debug_Flags; // none: no debug lines
    interpolate := true;
    steps: s64; // fixed steps taken
}

// Starts physics for a game: makes the world (once; calling again returns the same service) and
// adds its systems. `settings` is used the first time only; change it later through
// `physics_settings(game)`.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// service := enable_physics(game, .{ gravity = Vec3.{ 0, -3, 0 } });
// assert(enable_physics(game) == service);
// assert(physics_settings(game).gravity.y == -3);
// ```
enable_physics :: (game: *Game, settings := Phys.Physics_Settings.{}) -> *Physics_Service {
    existing := find_service(game, "physics");
    if existing return cast(*Physics_Service) existing;

    service := New(Physics_Service);

    make_world(service, game, settings);
    add_service(game, "physics", service, close_physics);

    add_system(game, "characters", .FIXED_UPDATE, run_characters, 90);
    add_system(game, "physics step", .FIXED_UPDATE, run_physics_step, 100);
    add_system(game, "physics transforms", .UPDATE, run_physics_transforms, -100);
    add_system(game, "physics debug", .POST_UPDATE, run_physics_debug);

    return service;
}

// The physics service, or null before `enable_physics`.
physics :: (game: *Game) -> *Physics_Service {
    return cast(*Physics_Service) find_service(game, "physics");
}

// The world's settings; the editor shows a slider for each member (read their `@range` notes with
// `type_info(Phys.Physics_Settings)` and `member_range`). Null before `enable_physics`.
physics_settings :: (game: *Game) -> *Phys.Physics_Settings {
    service := physics(game);
    if !service return null;
    return *service.world.settings;
}

// What the last fixed step did: bodies, pairs, contacts, iterations, allocations.
physics_stats :: (game: *Game) -> Phys.Physics_Stats {
    service := physics(game);
    if !service return .{};
    return service.world.stats;
}

// The events of this frame's fixed steps (all of them, oldest first). They stay until the next
// frame that steps.
collision_events :: (game: *Game) -> [] Collision_Event {
    service := physics(game);
    if !service return .[];
    return service.events;
}

// The events of the latest fixed step only.
step_events :: (game: *Game) -> [] Collision_Event {
    service := physics(game);
    if !service return .[];
    return array_view(service.events, service.step_events_start, service.events.count - service.step_events_start);
}

// The first thing a ray hits, or `.hit == false`. `direction` need not be normalized.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// enable_physics(game);
// floor := spawn_with(*game.world, Transform.{}, Rigid_Body.{ kind = .STATIC }, Collider.{ size = Vec3.{ 10, 1, 10 } });
// tick(game, 1.0 / 60);
// hit := raycast(game, Vec3.{ 0, 5, 0 }, Vec3.{ 0, -1, 0 }, 100);
// assert(hit.hit && hit.entity == floor && approx_equal(hit.distance, 4.5, 0.001));
// ```
raycast :: (game: *Game, origin: Vec3, direction: Vec3, max_distance: float,
            filter := Physics_Filter.{}) -> Physics_Hit {
    service := physics(game);
    if !service return .{};

    hit := Phys.raycast(service.world, .{ origin = origin, direction = normalize_or_zero(direction) }, max_distance,
                        to_query_filter(service, filter));

    return to_hit(service, hit.hit, hit.body, hit.point, hit.normal, hit.distance);
}

// Every hit along a ray, nearest first, appended to `out` (which is cleared first).
raycast_all :: (game: *Game, origin: Vec3, direction: Vec3, max_distance: float, out: *[..] Physics_Hit,
                filter := Physics_Filter.{}) {
    out.count = 0;
    service := physics(game);
    if !service return;

    service.scratch_hits.count = 0;
    Phys.raycast_all(service.world, .{ origin = origin, direction = normalize_or_zero(direction) }, max_distance,
                     to_query_filter(service, filter), *service.scratch_hits);
    for service.scratch_hits array_add(out, to_hit(service, true, it.body, it.point, it.normal, it.distance));
}

// Every entity whose body overlaps the collider's shape placed at `at`, appended to `out`
// (cleared first).
overlap :: (game: *Game, collider: Collider, at: Transform, out: *[..] Entity, filter := Physics_Filter.{}) {
    out.count = 0;
    service := physics(game);
    if !service return;

    shape := shape_for(service, game, collider, at.scale);
    if shape.index == 0 return;

    service.scratch.count = 0;
    Phys.overlap(service.world, shape, to_phys_transform(at), to_query_filter(service, filter), *service.scratch);

    for service.scratch {
        link := link_of(service, it);
        if link array_add(out, link.entity);
    }
}

// Sweeps the collider's shape from `at` along `direction` and returns the first body it touches;
// `distance` is how far it traveled.
shape_cast :: (game: *Game, collider: Collider, at: Transform, direction: Vec3, max_distance: float,
               filter := Physics_Filter.{}) -> Physics_Hit {
    service := physics(game);
    if !service return .{};

    shape := shape_for(service, game, collider, at.scale);
    if shape.index == 0 return .{};

    hit := Phys.shape_cast(service.world, shape, to_phys_transform(at), normalize_or_zero(direction), max_distance,
                           to_query_filter(service, filter));

    return to_hit(service, hit.hit, hit.body, hit.point, hit.normal, hit.distance);
}

// The simulation's exact position of an entity's body (not interpolated); the entity's own
// position when it has no body.
body_position :: (game: *Game, e: Entity) -> Vec3 {
    service := physics(game);
    id, ok := body_of(service, game, e);
    if !ok return ifx has(*game.world, e, Transform) then get(*game.world, e, Transform).position else .{};
    return Phys.get_position(service.world, id);
}

// The simulation's exact rotation of an entity's body.
body_rotation :: (game: *Game, e: Entity) -> Quat {
    service := physics(game);
    id, ok := body_of(service, game, e);
    if !ok return .{ 0, 0, 0, 1 };
    return Phys.get_rotation(service.world, id);
}

// The linear velocity of an entity's body.
linear_velocity :: (game: *Game, e: Entity) -> Vec3 {
    service := physics(game);
    id, ok := body_of(service, game, e);
    if !ok return .{};
    return Phys.get_linear_velocity(service.world, id);
}

// Sets the linear velocity of an entity's body.
set_linear_velocity :: (game: *Game, e: Entity, v: Vec3) {
    service := physics(game);
    id, ok := body_of(service, game, e);
    if ok Phys.set_linear_velocity(service.world, id, v);
}

// The angular velocity (radians per second, world axes) of an entity's body.
angular_velocity :: (game: *Game, e: Entity) -> Vec3 {
    service := physics(game);
    id, ok := body_of(service, game, e);
    if !ok return .{};
    return Phys.get_angular_velocity(service.world, id);
}

// Gives an entity's body an impulse at its center of mass (kg m/s).
apply_impulse :: (game: *Game, e: Entity, impulse: Vec3) {
    service := physics(game);
    id, ok := body_of(service, game, e);
    if ok Phys.apply_impulse(service.world, id, impulse);
}

// Pushes an entity's body with a force (N) for the next step only.
apply_force :: (game: *Game, e: Entity, force: Vec3) {
    service := physics(game);
    id, ok := body_of(service, game, e);
    if ok Phys.apply_force(service.world, id, force);
}

// Whether an entity's body is asleep.
is_sleeping :: (game: *Game, e: Entity) -> bool {
    service := physics(game);
    id, ok := body_of(service, game, e);
    return ok && Phys.is_asleep(service.world, id);
}

// Makes a character jump: sets its upward speed (meters per second).
jump :: (game: *Game, e: Entity, speed: float) {
    cc := get(*game.world, e, Character_Controller);
    if cc cc.vertical_speed = speed;
}

// Writes the physics state (bodies, velocities, contacts, sleeping) for a rollback snapshot.
save_physics :: (game: *Game, out: *[..] u8) {
    service := physics(game);
    if service Phys.save_state(service.world, out);
}

// Restores a snapshot made by `save_physics`, then re-attaches bodies to their entities and writes
// their transforms. Returns false if the bytes do not fit this world.
load_physics :: (game: *Game, bytes: [] u8) -> bool {
    service := physics(game);
    if !service || !Phys.load_state(service.world, bytes) return false;

    world := service.world;
    for i: 0..Phys.body_count(world) - 1 {
        id := Phys.body_at(world, i);
        user := Phys.get_user_data(world, id);
        e := Entity.{ cast(u32) (user & 0xFFFF_FFFF), cast(u32) (user >> 32) };

        link := ensure_link(service, id);
        link.entity = e;
        link.generation = id.generation;
        link.position = Phys.get_position(world, id);
        link.rotation = Phys.get_rotation(world, id);
        link.prev_position = link.position;
        link.prev_rotation = link.rotation;

        if !alive(*game.world, e) continue;

        rb := get(*game.world, e, Rigid_Body);
        if !rb continue;

        rb.handle = pack_body(id);
        link.body = rb.*;

        t := get(*game.world, e, Transform);
        if t {
            if rb.kind == .DYNAMIC {
                t.position = link.position;
                t.rotation = link.rotation;
            }

            link.last_position = t.position;
            link.last_rotation = t.rotation;
        }
    }

    service.events.count = 0;
    service.step_events_start = 0;

    return true;
}

// A hash of the whole physics state, for checking that two machines agree.
physics_hash :: (game: *Game) -> u64 {
    service := physics(game);
    if !service return 0;
    return Phys.state_hash(service.world);
}

#scope_module

// Sets up the world for a service.
make_world :: (service: *Physics_Service, game: *Game, settings: Phys.Physics_Settings) {
    s := settings;
    s.fixed_dt = game.time.fixed_dt;
    service.world = Phys.create_world(s);
}

close_physics :: (game: *Game, data: *void) {
    service := cast(*Physics_Service) data;

    Phys.close(service.world);
    array_free(service.links);
    array_free(service.shapes);
    array_free(service.events);
    array_free(service.lines);
    array_free(service.scratch);
    array_free(service.rebuilds);
    array_free(service.scratch_vertices);
    array_free(service.scratch_indices);
    array_free(service.scratch_hits);
    Basic.free(service);
}

// A body's id as stored in `Rigid_Body.handle`.
pack_body :: inline (id: Phys.Body_Id) -> u64 {
    return ((cast(u64) id.generation) << 32) | id.index;
}

// The inverse of `pack_body`.
unpack_body :: inline (handle: u64) -> Phys.Body_Id {
    return .{ cast(u32) (handle & 0xFFFF_FFFF), cast(u32) (handle >> 32) };
}

// An entity stored in a body's `user_data`.
pack_entity :: inline (e: Entity) -> u64 {
    return ((cast(u64) e.generation) << 32) | e.index;
}

// The body of an entity, if it has a live one.
body_of :: (service: *Physics_Service, game: *Game, e: Entity) -> Phys.Body_Id, bool {
    if !service || !alive(*game.world, e) return .{}, false;

    rb := get(*game.world, e, Rigid_Body);
    if !rb || rb.handle == 0 return .{}, false;

    id := unpack_body(rb.handle);

    return id, Phys.is_valid(service.world, id);
}

// The bookkeeping of a body, if it is the one in its slot.
link_of :: (service: *Physics_Service, id: Phys.Body_Id) -> *Body_Link {
    if id.index >= cast(u32) service.links.count return null;
    link := *service.links[id.index];
    if link.generation != id.generation return null;
    return link;
}

// The bookkeeping of a body, growing the table to hold its slot.
ensure_link :: (service: *Physics_Service, id: Phys.Body_Id) -> *Body_Link {
    while service.links.count <= id.index array_add(*service.links);
    return *service.links[id.index];
}

to_phys_transform :: (t: Transform) -> Transform {
    return .{ position = t.position, rotation = t.rotation, scale = .{ 1, 1, 1 } };
}

to_query_filter :: (service: *Physics_Service, filter: Physics_Filter) -> Phys.Query_Filter {
    result := Phys.Query_Filter.{ mask = filter.mask, include_sensors = filter.include_sensors };

    if filter.ignore != NO_ENTITY {
        // Find the body by scanning links: queries that ignore something are rare.
        for service.links if it.entity == filter.ignore {
            id := Phys.Body_Id.{ cast(u32) it_index, it.generation };
            if Phys.is_valid(service.world, id) result.exclude = id;
        }
    }

    return result;
}

to_hit :: (service: *Physics_Service, hit: bool, body: Phys.Body_Id, point: Vec3, normal: Vec3,
           distance: float) -> Physics_Hit {
    result: Physics_Hit;
    if !hit return result;

    result.hit = true;
    result.point = point;
    result.normal = normal;
    result.distance = distance;

    link := link_of(service, body);
    if link result.entity = link.entity;

    return result;
}

colliders_equal :: (a: Collider, b: Collider) -> bool {
    return a.shape == b.shape && a.size == b.size && a.radius == b.radius && a.height == b.height
        && a.mesh == b.mesh && a.offset == b.offset;
}

// Whether two rigid bodies differ in something that needs the body rebuilt.
needs_rebuild :: (a: Rigid_Body, b: Rigid_Body) -> bool {
    return a.kind != b.kind || a.sensor != b.sensor || a.lock_rotation != b.lock_rotation
        || a.continuous != b.continuous;
}

// The shape for a collider at a scale, made on first use and shared afterwards. Returns a null id
// (index 0) for a collider that cannot be made (a mesh that is missing or has too few points).
shape_for :: (service: *Physics_Service, game: *Game, c: Collider, scale: Vec3) -> Phys.Shape_Id {
    for service.shapes {
        if it.shape == c.shape && it.size == c.size && it.radius == c.radius && it.height == c.height
            && it.mesh == c.mesh && it.offset == c.offset && it.scale == scale return it.id;
    }

    world := service.world;
    sx := abs(scale.x);
    sy := abs(scale.y);
    sz := abs(scale.z);
    id: Phys.Shape_Id;

    if #complete c.shape == {
        case .BOX;
            id = Phys.create_shape_box(world, .{ c.size.x * 0.5 * sx, c.size.y * 0.5 * sy, c.size.z * 0.5 * sz });
        case .SPHERE;
            id = Phys.create_shape_sphere(world, c.radius * max(sx, max(sy, sz)));
        case .CAPSULE;
            id = Phys.create_shape_capsule(world, c.radius * max(sx, sz), c.height * 0.5 * sy);
        case .CONVEX_HULL;
            id = hull_from_mesh(service, game, c.mesh, scale);
        case .TRIANGLE_MESH;
            id = mesh_from_mesh(service, game, c.mesh, scale);
    }

    if id.index == 0 return id;

    if c.offset != .{} {
        child := Phys.Compound_Desc.{ shape = id, position = c.offset * scale, rotation = .{ 0, 0, 0, 1 } };
        id = Phys.create_shape_compound(world, .[child]);
    }

    array_add(*service.shapes, .{ c.shape, c.size, c.radius, c.height, c.mesh, c.offset, scale, id });

    return id;
}

// A convex hull around a mesh's vertices. A mesh with more hull vertices than the physics module
// supports is reduced to its extreme points along a fixed set of directions first.
hull_from_mesh :: (service: *Physics_Service, game: *Game, handle: Mesh_Handle, scale: Vec3) -> Phys.Shape_Id {
    mesh := get(*game.assets.meshes, handle);
    if !mesh return .{};

    points := *service.scratch_vertices;
    points.count = 0;
    for mesh.vertices array_add(points, it.position * scale);

    id := Phys.create_shape_hull(service.world, points.*);
    if id.index != 0 return id;

    // Too many hull vertices: keep the extreme point in each of 98 directions.
    reduced: [..] Vec3;

    defer array_free(reduced);

    for x: -2..2 for y : -2..2 for z : -2..2 {
        dir := Vec3.{ cast(float) x, cast(float) y, cast(float) z };
        if dir == .{} continue;

        best := points.*[0];
        best_dot := dot(best, dir);

        for points.* if dot(it, dir) > best_dot {
            best = it;
            best_dot = dot(it, dir);
        }

        known := false;
        for reduced if it == best known = true;
        if !known array_add(*reduced, best);
    }

    return Phys.create_shape_hull(service.world, reduced);
}

// A triangle mesh (static geometry; dynamic bodies with one collide as the mesh's bounds).
mesh_from_mesh :: (service: *Physics_Service, game: *Game, handle: Mesh_Handle, scale: Vec3) -> Phys.Shape_Id {
    mesh := get(*game.assets.meshes, handle);
    if !mesh || mesh.indices.count < 3 return .{};

    points := *service.scratch_vertices;
    points.count = 0;
    for mesh.vertices array_add(points, it.position * scale);

    indices := *service.scratch_indices;
    indices.count = 0;
    for mesh.indices array_add(indices, cast(s32) it);

    return Phys.create_shape_mesh(service.world, points.*, indices.*);
}

// Makes the body for an entity's components and records it.
create_body :: (service: *Physics_Service, game: *Game, e: Entity, rb: *Rigid_Body, collider: Collider,
                t: Transform, velocity := Vec3.{}, spin := Vec3.{}) {
    shape := shape_for(service, game, collider, t.scale);
    if shape.index == 0 return;

    desc := Phys.Body_Desc.{
        shape = shape,
        kind = cast(Phys.Body_Kind) rb.kind,
        position = t.position,
        rotation = t.rotation,
        linear_velocity = velocity,
        angular_velocity = spin,
        friction = rb.friction,
        restitution = rb.restitution,
        linear_damping = rb.linear_damping,
        angular_damping = rb.angular_damping,
        gravity_scale = rb.gravity_scale,
        layer = rb.layer,
        mask = rb.mask,
        user_data = pack_entity(e),
        sensor = rb.sensor,
        ccd = rb.continuous,
        lock_rotation = rb.lock_rotation,
    };

    id := Phys.add_body(service.world, desc);

    if rb.kind == .DYNAMIC Phys.set_mass(service.world, id, rb.mass);

    link := ensure_link(service, id);
    link.* = .{
        entity = e,
        generation = id.generation,
        prev_position = t.position,
        prev_rotation = t.rotation,
        position = t.position,
        rotation = t.rotation,
        last_position = t.position,
        last_rotation = t.rotation,
        body = rb.*,
        collider = collider,
        scale = t.scale,
    };

    rb.handle = pack_body(id);
    link.body.handle = rb.handle;
}

// Turns the world's events of the last operation into entity events.
collect_events :: (service: *Physics_Service) {
    for e: Phys.get_events(service.world) {
        a := link_of(service, e.a);
        b := link_of(service, e.b);

        if !a || !b continue;

        out: Collision_Event;
        out.kind = cast(Collision_Kind) e.kind;
        out.a = a.entity;
        out.b = b.entity;
        out.point = e.point;
        out.normal = e.normal;
        out.impulse = e.impulse;
        array_add(*service.events, out);
    }
}

// The rotation change from `from` to `to` as an angular velocity over `dt`.
angular_delta :: (from: Quat, to: Quat, dt: float) -> Vec3 {
    dq := normalize_or(to * conjugate(from), Quat.IDENTITY);
    if dq.w < 0 dq = .{ -dq.x, -dq.y, -dq.z, -dq.w };

    axis := Vec3.{ dq.x, dq.y, dq.z };
    len := length(axis);

    if len < 0.000001 return .{};

    return axis * (2 * datan2(len, dq.w) / (len * dt));
}

// The fixed-step system: keeps bodies in step with components, steps the world, collects events.
run_physics_step :: (game: *Game) {
    service := physics(game);
    world := service.world;
    dt := game.time.fixed_dt;

    world.settings.fixed_dt = dt;

    // A new frame's events replace the last frame's.
    if service.events_frame != game.time.frame {
        service.events.count = 0;
        service.events_frame = game.time.frame;
    }

    service.step_events_start = service.events.count;
    world.events.count = 0; // what is left of the last step has been collected

    // Bodies whose entity or components are gone, or that were reset, are removed. Walking
    // backwards is safe because removal moves the last body into the hole.
    i := Phys.body_count(world) - 1;
    while i >= 0 {
        id := Phys.body_at(world, i);
        link := link_of(service, id);

        i -= 1;

        keep := link != null && alive(*game.world, link.entity);
        if keep {
            rb := get(*game.world, link.entity, Rigid_Body);

            keep = rb != null && has(*game.world, link.entity, Collider) && has(*game.world, link.entity, Transform)
                && rb.handle == pack_body(id) && !needs_rebuild(rb.*, link.body);
            if keep {
                c := get(*game.world, link.entity, Collider);
                scale := get(*game.world, link.entity, Transform).scale;
                keep = colliders_equal(c.*, link.collider) && scale == link.scale;
            }
        }

        if !keep {
            // Remember the motion of a body being rebuilt, so that it does not stop.
            if link && alive(*game.world, link.entity) {
                rb := get(*game.world, link.entity, Rigid_Body);
                if rb && rb.handle == pack_body(id) {
                    array_add(*service.rebuilds, .{ link.entity, Phys.get_linear_velocity(world, id),
                                                    Phys.get_angular_velocity(world, id) });
                }
            }

            Phys.remove_body(world, id);
            collect_events(service);
        }
    }

    // Bodies for entities that have the components and no body; pushes for those that have one.
    for view: query(*game.world, .[Rigid_Body, Collider, Transform]) {
        bodies := column(view, Rigid_Body);
        colliders := column(view, Collider);
        transforms := column(view, Transform);
        list := entities(view);

        for *rb, row: bodies {
            e := list[row];
            t := transforms[row];
            id := unpack_body(rb.handle);

            link := link_of(service, id);

            if rb.handle == 0 || !Phys.is_valid(world, id) || !link || link.entity != e {
                velocity, spin: Vec3;

                // A body being rebuilt keeps its velocity.
                for service.rebuilds if it.entity == e {
                    velocity = it.velocity;
                    spin = it.spin;
                    remove it;
                }

                create_body(service, game, e, rb, colliders[row], t, velocity, spin);
                continue;
            }

            push_to_body(service, link, id, rb, t, dt);
        }
    }

    service.rebuilds.count = 0;
    collect_events(service);

    Phys.step_once(world);
    service.steps += 1;
    collect_events(service);

    // Remember where every body is, for interpolation.
    for k: 0..Phys.body_count(world) - 1 {
        id := Phys.body_at(world, k);
        link := link_of(service, id);

        if !link continue;

        link.prev_position = link.position;
        link.prev_rotation = link.rotation;
        link.position = Phys.get_position(world, id);
        link.rotation = Phys.get_rotation(world, id);
    }

    set_counter(.PHYSICS_BODIES_AWAKE, world.stats.bodies_awake);
    set_counter(.PHYSICS_PAIRS_TESTED, world.stats.pairs_tested);
    set_counter(.PHYSICS_CONTACTS, world.stats.contacts);
}

// Pushes what gameplay changed on an entity into its body.
push_to_body :: (service: *Physics_Service, link: *Body_Link, id: Phys.Body_Id, rb: *Rigid_Body, t: Transform,
                 dt: float) {
    world := service.world;

    // Cheap properties follow the component without rebuilding the body.
    if rb.friction != link.body.friction || rb.restitution != link.body.restitution {
        Phys.set_material(world, id, rb.friction, rb.restitution);
    }

    if rb.layer != link.body.layer || rb.mask != link.body.mask {
        Phys.set_collision_filter(world, id, rb.layer, rb.mask);
    }

    if rb.linear_damping != link.body.linear_damping || rb.angular_damping != link.body.angular_damping {
        Phys.set_damping(world, id, rb.linear_damping, rb.angular_damping);
    }

    if rb.gravity_scale != link.body.gravity_scale Phys.set_gravity_scale(world, id, rb.gravity_scale);
    if rb.mass != link.body.mass && rb.kind == .DYNAMIC Phys.set_mass(world, id, rb.mass);

    link.body = rb.*;

    moved := t.position != link.last_position || t.rotation != link.last_rotation;

    if rb.kind == .KINEMATIC {
        // Move by velocity so that the body pushes what it touches.
        current := Phys.get_position(world, id);
        Phys.set_linear_velocity(world, id, (t.position - current) / dt);
        Phys.set_angular_velocity(world, id, angular_delta(Phys.get_rotation(world, id), t.rotation, dt));
    } else if moved {
        Phys.set_position(world, id, t.position);
        Phys.set_rotation(world, id, t.rotation);
        link.prev_position = t.position;
        link.prev_rotation = t.rotation;
        link.position = t.position;
        link.rotation = t.rotation;
    }

    link.last_position = t.position;
    link.last_rotation = t.rotation;
}

// Writes dynamic bodies' poses to their entities' transforms.
run_physics_transforms :: (game: *Game) {
    service := physics(game);
    world := service.world;
    alpha := ifx service.interpolate then clamp(game.time.alpha, 0, 1) else 1.0;

    for i: 0..Phys.body_count(world) - 1 {
        id := Phys.body_at(world, i);
        link := link_of(service, id);

        if !link || link.body.kind != .DYNAMIC continue;

        t := get(*game.world, link.entity, Transform);
        if !t continue;

        position := mix(link.prev_position, link.position, alpha);
        rotation := nlerp(link.prev_rotation, link.rotation, alpha);

        t.position = position;
        t.rotation = rotation;
        link.last_position = position;
        link.last_rotation = rotation;
    }
}

// Moves every character controller by its desired velocity plus gravity.
run_characters :: (game: *Game) {
    service := physics(game);
    world := service.world;
    dt := game.time.fixed_dt;
    gravity := world.settings.gravity;

    for view: query(*game.world, .[Character_Controller, Transform]) {
        controllers := column(view, Character_Controller);
        transforms := column(view, Transform);

        for *cc, row: controllers {
            t := *transforms[row];

            if !cc.ready {
                capsule := Collider.{ shape = .CAPSULE, radius = cc.radius, height = max(cc.height - 2 * cc.radius, 0) };
                shape := shape_for(service, game, capsule, .{ 1, 1, 1 });

                cc.state = .{};
                cc.state.radius = cc.radius;
                cc.state.half_height = max(cc.height * 0.5 - cc.radius, 0);
                cc.state.shape = shape;
                cc.state.position = t.position;
                cc.ready = true;
            }

            c := *cc.state;
            if t.position != c.position c.position = t.position; // teleported

            c.max_slope = cc.max_slope;
            c.step_height = cc.step_height;
            c.push_strength = cc.push_strength;
            c.filter.mask = cc.mask;

            if c.on_ground && cc.vertical_speed < 0 cc.vertical_speed = 0;
            else cc.vertical_speed += gravity.y * cc.gravity_scale * dt;

            desired := cc.desired;
            desired.y += cc.vertical_speed;
            Phys.move_character(world, c, desired, dt);

            // Bumping a ceiling stops the rise.
            if cc.vertical_speed > 0 && c.velocity.y < 0.5 * cc.vertical_speed cc.vertical_speed = 0;

            cc.grounded = c.on_ground;
            cc.velocity = c.velocity;
            t.position = c.position;
        }
    }
}

// Draws the physics world into the game's debug lines.
run_physics_debug :: (game: *Game) {
    service := physics(game);
    if service.debug_flags == 0 return;

    service.lines.count = 0;
    Phys.debug_draw(service.world, *service.lines, service.debug_flags);
    for service.lines line(*game.debug, it.a, it.b, it.color);
}

#scope_file

Basic :: #import "Basic";
