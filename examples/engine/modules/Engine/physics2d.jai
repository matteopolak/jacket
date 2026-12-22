// 2D physics in the engine: the `Physics2D` module's world driven by components, the way
// `physics.jai` drives the 3D one. An entity with `Transform`, `Rigid_Body_2D` and `Collider_2D`
// becomes a body in the plane z = const: position is `Transform.position.xy`, angle is the
// rotation about z.
//
// ```jai,no_run
// game := create_game(.{ window = false, threads = 0 });
// enable_physics_2d(game);
// spawn_with(*game.world, Transform.{}, Rigid_Body_2D.{ kind = .STATIC }, Collider_2D.{ size = Vec2.{ 20, 1 } });
// spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 4, 0 } }, Rigid_Body_2D.{}, Collider_2D.{ shape = .CIRCLE });
// for 1..120 tick(game, 1.0 / 60);
// ```
//
// The same rules as 3D apply: bodies follow the components, edits to `Transform` teleport dynamic
// and static bodies and drive kinematic ones, dynamic bodies' transforms are written back (and
// interpolated by `game.time.alpha`) in UPDATE, events are collected for gameplay, and the state can
// be saved, loaded and hashed for rollback.

P2 :: #import,dir "../Physics2D";

// A rigid body in the 2D world.
Rigid_Body_2D :: struct {
    kind: Body_Kind = .DYNAMIC;
    density: float = 1; @range(0.01,100)
    friction: float = 0.6; @range(0,2)
    restitution: float = 0.1; @range(0,1)
    linear_damping: float = 0.0; @range(0,5)
    angular_damping: float = 0.05; @range(0,5)
    gravity_scale: float = 1; @range(-5,5)
    layer: u32 = 1;
    mask: u32 = 0xFFFF_FFFF;
    bullet: bool; // continuous collision against static shapes
    sensor: bool;
    fixed_rotation: bool;
    handle: u64; @hidden // the world's body id, set by the engine
}

// What a 2D collider is.
Collider_Shape_2D :: enum u8 {
    BOX;
    CIRCLE;
    CAPSULE;
}

// The shape of a 2D body, in the entity's space.
Collider_2D :: struct {
    shape: Collider_Shape_2D = .BOX;
    size: Vec2 = .{ 1, 1 }; @range(0.01,100) // box: full size
    radius: float = 0.5; @range(0.01,100) // circle, capsule
    height: float = 1; @range(0.01,100) // capsule: between the circle centers, along y
}

// What happened between two entities in 2D.
Collision_Kind_2D :: enum u8 {
    BEGIN;
    END;
    SENSOR_BEGIN; // `b` entered the sensor `a`
    SENSOR_END;
}

// One 2D collision event. `normal` and `point` are set for BEGIN.
Collision_Event_2D :: struct {
    kind: Collision_Kind_2D;
    a: Entity;
    b: Entity;
    normal: Vec2;
    point: Vec2;
}

// What a 2D ray found.
Physics_Hit_2D :: struct {
    hit: bool;
    entity: Entity;
    point: Vec2;
    normal: Vec2;
    distance: float;
}

// Per-body bookkeeping, indexed by the body's slot.
Body_Link_2D :: struct {
    entity: Entity;
    generation: u32;
    prev_position: Vec2;
    prev_angle: float;
    position: Vec2;
    angle: float;
    last_position: Vec3;
    last_rotation: Quat;
    body: Rigid_Body_2D;
    collider: Collider_2D;
}

// The motion of a 2D body that is being rebuilt.
Rebuild_Motion_2D :: struct {
    entity: Entity;
    velocity: Vec2;
    spin: float;
}

// The 2D world and what ties it to the game. Find it with `physics_2d(game)`.
Physics_2D_Service :: struct {
    world: *P2.World2D;
    links: [..] Body_Link_2D;
    events: [..] Collision_Event_2D; // this frame's events
    events_frame: s64;
    lines: [..] P2.Debug_Line2D;
    debug_flags: P2.Debug_Flags2D; // none: no debug lines
    interpolate := true;
    rebuilds: [..] Rebuild_Motion_2D;
    bodies_scratch: [..] P2.Body2D_Id;
    steps: s64;
}

// Starts 2D physics for a game (once; calling again returns the same service). `settings` is
// used the first time; change it later through `physics_2d_settings`.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// service := enable_physics_2d(game, .{ gravity = Vec2.{ 0, -3 } });
// assert(enable_physics_2d(game) == service);
// assert(physics_2d_settings(game).gravity.y == -3);
// ```
enable_physics_2d :: (game: *Game, settings := P2.Settings2D.{}) -> *Physics_2D_Service {
    existing := find_service(game, "physics2d");
    if existing return cast(*Physics_2D_Service) existing;

    service := New(Physics_2D_Service);
    s := settings;
    s.fixed_dt = game.time.fixed_dt;
    service.world = P2.create_world(s);
    add_service(game, "physics2d", service, close_physics_2d);

    add_system(game, "physics 2d step", .FIXED_UPDATE, run_physics_2d_step, 100);
    add_system(game, "physics 2d transforms", .UPDATE, run_physics_2d_transforms, -100);
    add_system(game, "physics 2d debug", .POST_UPDATE, run_physics_2d_debug);

    return service;
}

// The 2D physics service, or null before `enable_physics_2d`.
physics_2d :: (game: *Game) -> *Physics_2D_Service {
    return cast(*Physics_2D_Service) find_service(game, "physics2d");
}

// The 2D world's settings, for the editor's sliders (`@range` notes on `P2.Settings2D`).
physics_2d_settings :: (game: *Game) -> *P2.Settings2D {
    service := physics_2d(game);
    if !service return null;
    return *service.world.settings;
}

// What the last 2D step did.
physics_2d_stats :: (game: *Game) -> P2.Stats2D {
    service := physics_2d(game);
    if !service return .{};
    return service.world.stats;
}

// The events of this frame's fixed steps.
collision_events_2d :: (game: *Game) -> [] Collision_Event_2D {
    service := physics_2d(game);
    if !service return .[];
    return service.events;
}

// The first thing a 2D ray hits. `translation` is the ray's whole length and direction.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// enable_physics_2d(game);
// floor := spawn_with(*game.world, Transform.{}, Rigid_Body_2D.{ kind = .STATIC }, Collider_2D.{ size = Vec2.{ 10, 1 } });
// tick(game, 1.0 / 60);
// hit := raycast_2d(game, Vec2.{ 0, 5 }, Vec2.{ 0, -10 });
// assert(hit.hit && hit.entity == floor && approx_equal(hit.distance, 4.5, 0.001));
// ```
raycast_2d :: (game: *Game, origin: Vec2, translation: Vec2, mask: u32 = 0xFFFF_FFFF) -> Physics_Hit_2D {
    service := physics_2d(game);
    if !service return .{};

    hit := P2.raycast(service.world, origin, translation, mask);
    result: Physics_Hit_2D;

    if !hit.hit return result;

    result.hit = true;
    result.point = hit.point;
    result.normal = hit.normal;
    result.distance = hit.fraction * length(translation);

    link := link_of_2d(service, hit.body);
    if link result.entity = link.entity;

    return result;
}

// Appends the entities whose bodies' boxes overlap `box` (cleared first).
overlap_box_2d :: (game: *Game, center: Vec2, size: Vec2, out: *[..] Entity, mask: u32 = 0xFFFF_FFFF) {
    out.count = 0;
    service := physics_2d(game);
    if !service return;

    service.bodies_scratch.count = 0;
    half := size * 0.5;

    P2.overlap_aabb(service.world, .{ center - half, center + half }, *service.bodies_scratch, mask);

    for service.bodies_scratch {
        link := link_of_2d(service, it);
        if link array_add(out, link.entity);
    }
}

// The exact (not interpolated) position of an entity's 2D body.
body_position_2d :: (game: *Game, e: Entity) -> Vec2 {
    service := physics_2d(game);
    id, ok := body_of_2d(service, game, e);
    if !ok return .{};
    return P2.body_position(service.world, id);
}

// The velocity of an entity's 2D body.
linear_velocity_2d :: (game: *Game, e: Entity) -> Vec2 {
    service := physics_2d(game);
    id, ok := body_of_2d(service, game, e);
    if !ok return .{};
    return P2.body_velocity(service.world, id);
}

// Sets the velocity of an entity's 2D body.
set_linear_velocity_2d :: (game: *Game, e: Entity, v: Vec2) {
    service := physics_2d(game);
    id, ok := body_of_2d(service, game, e);
    if ok P2.set_body_velocity(service.world, id, v);
}

// Gives an entity's 2D body an impulse at its center.
apply_impulse_2d :: (game: *Game, e: Entity, impulse: Vec2) {
    service := physics_2d(game);
    id, ok := body_of_2d(service, game, e);
    if ok P2.apply_impulse_to_center(service.world, id, impulse);
}

// Whether an entity's 2D body is asleep.
is_sleeping_2d :: (game: *Game, e: Entity) -> bool {
    service := physics_2d(game);
    id, ok := body_of_2d(service, game, e);
    return ok && !P2.is_body_awake(service.world, id);
}

// Writes the 2D physics state for a rollback snapshot. Free `state` with `P2.free_state`.
save_physics_2d :: (game: *Game, state: *P2.State2D) {
    service := physics_2d(game);
    if service P2.save_state(service.world, state);
}

// Restores a snapshot of `save_physics_2d`, re-attaches bodies to their entities and writes the
// transforms of dynamic bodies.
load_physics_2d :: (game: *Game, state: *P2.State2D) {
    service := physics_2d(game);
    if !service return;

    P2.load_state(service.world, state);
    world := service.world;

    for i: 0..P2.body_count(world) - 1 {
        id := P2.body_at(world, i);
        user := P2.body_user_data(world, id);
        e := Entity.{ cast(u32) (user & 0xFFFF_FFFF), cast(u32) (user >> 32) };

        link := ensure_link_2d(service, id);
        link.entity = e;
        link.generation = id.generation;
        link.position = P2.body_position(world, id);
        link.angle = P2.body_angle(world, id);
        link.prev_position = link.position;
        link.prev_angle = link.angle;

        if !alive(*game.world, e) continue;

        rb := get(*game.world, e, Rigid_Body_2D);
        t := get(*game.world, e, Transform);

        if !rb || !t continue;

        rb.handle = pack_body_2d(id);
        link.body = rb.*;
        if rb.kind == .DYNAMIC write_pose_2d(t, link.position, link.angle);

        link.last_position = t.position;
        link.last_rotation = t.rotation;
    }

    service.events.count = 0;
}

// A hash of the 2D physics state.
physics_hash_2d :: (game: *Game) -> u64 {
    service := physics_2d(game);
    if !service return 0;
    return P2.state_hash(service.world);
}

#scope_module

close_physics_2d :: (game: *Game, data: *void) {
    service := cast(*Physics_2D_Service) data;

    P2.close_world(service.world);
    array_free(service.links);
    array_free(service.events);
    array_free(service.lines);
    array_free(service.rebuilds);
    array_free(service.bodies_scratch);
    Basic.free(service);
}

pack_body_2d :: inline (id: P2.Body2D_Id) -> u64 {
    return ((cast(u64) id.generation) << 32) | id.index;
}

unpack_body_2d :: inline (handle: u64) -> P2.Body2D_Id {
    return .{ cast(u32) (handle & 0xFFFF_FFFF), cast(u32) (handle >> 32) };
}

pack_entity_2d :: inline (e: Entity) -> u64 {
    return ((cast(u64) e.generation) << 32) | e.index;
}

body_of_2d :: (service: *Physics_2D_Service, game: *Game, e: Entity) -> P2.Body2D_Id, bool {
    if !service || !alive(*game.world, e) return .{}, false;

    rb := get(*game.world, e, Rigid_Body_2D);
    if !rb || rb.handle == 0 return .{}, false;

    id := unpack_body_2d(rb.handle);

    return id, P2.is_valid(service.world, id);
}

link_of_2d :: (service: *Physics_2D_Service, id: P2.Body2D_Id) -> *Body_Link_2D {
    if id.index >= cast(u32) service.links.count return null;
    link := *service.links[id.index];
    if link.generation != id.generation return null;
    return link;
}

ensure_link_2d :: (service: *Physics_2D_Service, id: P2.Body2D_Id) -> *Body_Link_2D {
    while service.links.count <= id.index array_add(*service.links);
    return *service.links[id.index];
}

// The angle of a transform's rotation about z.
angle_of :: (q: Quat) -> float {
    return 2 * datan2(q.z, q.w);
}

// Writes a 2D pose to a transform, leaving z alone.
write_pose_2d :: (t: *Transform, position: Vec2, angle: float) {
    t.position.x = position.x;
    t.position.y = position.y;
    t.rotation = quat_axis_angle(.{ 0, 0, 1 }, angle);
}

to_body_kind_2d :: (kind: Body_Kind) -> P2.Body_Kind2D {
    if kind == .STATIC return .STATIC;
    if kind == .KINEMATIC return .KINEMATIC;
    return .DYNAMIC;
}

to_shape_2d :: (c: Collider_2D, scale: Vec3) -> P2.Shape2D {
    sx := abs(scale.x);
    sy := abs(scale.y);

    if #complete c.shape == {
        case .BOX;
            return P2.box_shape(c.size.x * 0.5 * sx, c.size.y * 0.5 * sy);
        case .CIRCLE;
            return P2.circle_shape(c.radius * max(sx, sy));
        case .CAPSULE;
            half := c.height * 0.5 * sy;

            return P2.capsule_shape(.{ 0, -half }, .{ 0, half }, c.radius * sx);
    }
}

colliders_equal_2d :: (a: Collider_2D, b: Collider_2D) -> bool {
    return a.shape == b.shape && a.size == b.size && a.radius == b.radius && a.height == b.height;
}

needs_rebuild_2d :: (a: Rigid_Body_2D, b: Rigid_Body_2D) -> bool {
    return a.kind != b.kind || a.sensor != b.sensor || a.fixed_rotation != b.fixed_rotation
        || a.bullet != b.bullet || a.density != b.density || a.layer != b.layer || a.mask != b.mask
        || a.friction != b.friction || a.restitution != b.restitution;
}

// Makes the body for an entity's components.
create_body_2d :: (service: *Physics_2D_Service, e: Entity, rb: *Rigid_Body_2D, collider: Collider_2D, t: Transform,
                   velocity := Vec2.{}, spin := 0.0) {
    def := P2.Body_Def2D.{
        kind = to_body_kind_2d(rb.kind),
        position = truncate(t.position),
        angle = angle_of(t.rotation),
        linear_velocity = velocity,
        angular_velocity = spin,
        linear_damping = rb.linear_damping,
        angular_damping = rb.angular_damping,
        gravity_scale = rb.gravity_scale,
        fixed_rotation = rb.fixed_rotation,
        bullet = rb.bullet,
        user_data = pack_entity_2d(e),
    };

    material := P2.Material2D.{
        density = rb.density,
        friction = rb.friction,
        restitution = rb.restitution,
        layer = rb.layer,
        mask = rb.mask,
        sensor = rb.sensor,
    };

    id := P2.add_body(service.world, def, to_shape_2d(collider, t.scale), material);

    link := ensure_link_2d(service, id);
    link.* = .{
        entity = e,
        generation = id.generation,
        prev_position = truncate(t.position),
        prev_angle = def.angle,
        position = truncate(t.position),
        angle = def.angle,
        last_position = t.position,
        last_rotation = t.rotation,
        body = rb.*,
        collider = collider,
    };

    rb.handle = pack_body_2d(id);
    link.body.handle = rb.handle;
}

// Turns the world's events since the last call into entity events. It takes them, so none is reported twice.
collect_events_2d :: (service: *Physics_2D_Service) {
    for e: service.world.events {
        a := link_of_2d(service, e.a);
        b := link_of_2d(service, e.b);

        if !a || !b continue;

        out := Collision_Event_2D.{ kind = cast(Collision_Kind_2D) e.kind, a = a.entity, b = b.entity,
                                    normal = e.normal, point = e.point };

        array_add(*service.events, out);
    }

    service.world.events.count = 0;
}

run_physics_2d_step :: (game: *Game) {
    service := physics_2d(game);
    world := service.world;
    dt := game.time.fixed_dt;

    world.settings.fixed_dt = dt;

    if service.events_frame != game.time.frame {
        service.events.count = 0;
        service.events_frame = game.time.frame;
    }

    // Remove bodies whose entity or components are gone, or that must be rebuilt, remembering the
    // motion of the rebuilt ones.
    i := P2.body_count(world) - 1;
    while i >= 0 {
        id := P2.body_at(world, i);
        link := link_of_2d(service, id);

        i -= 1;

        keep := link != null && alive(*game.world, link.entity);
        if keep {
            rb := get(*game.world, link.entity, Rigid_Body_2D);
            collider := get(*game.world, link.entity, Collider_2D);

            keep = rb != null && collider != null && has(*game.world, link.entity, Transform)
                && rb.handle == pack_body_2d(id) && !needs_rebuild_2d(rb.*, link.body)
                && colliders_equal_2d(collider.*, link.collider);
        }

        if !keep {
            if link && alive(*game.world, link.entity) {
                rb := get(*game.world, link.entity, Rigid_Body_2D);
                if rb && rb.handle == pack_body_2d(id) {
                    array_add(*service.rebuilds, .{ link.entity, P2.body_velocity(world, id),
                                                    P2.body_angular_velocity(world, id) });
                }
            }

            P2.destroy_body(world, id);
            collect_events_2d(service);
        }
    }

    for view: query(*game.world, .[Rigid_Body_2D, Collider_2D, Transform]) {
        bodies := column(view, Rigid_Body_2D);
        colliders := column(view, Collider_2D);
        transforms := column(view, Transform);
        list := entities(view);

        for *rb, row: bodies {
            e := list[row];
            t := transforms[row];
            id := unpack_body_2d(rb.handle);
            link := link_of_2d(service, id);

            if rb.handle == 0 || !P2.is_valid(world, id) || !link || link.entity != e {
                velocity: Vec2;
                spin := 0.0;

                for service.rebuilds if it.entity == e {
                    velocity = it.velocity;
                    spin = it.spin;
                    remove it;
                }

                create_body_2d(service, e, rb, colliders[row], t, velocity, spin);
                continue;
            }

            push_to_body_2d(service, link, id, rb, t, dt);
        }
    }

    service.rebuilds.count = 0;
    collect_events_2d(service);

    P2.step(world, dt);
    service.steps += 1;
    collect_events_2d(service);

    for k: 0..P2.body_count(world) - 1 {
        id := P2.body_at(world, k);
        link := link_of_2d(service, id);

        if !link continue;

        link.prev_position = link.position;
        link.prev_angle = link.angle;
        link.position = P2.body_position(world, id);
        link.angle = P2.body_angle(world, id);
    }
}

// Pushes what gameplay changed on an entity into its body.
push_to_body_2d :: (service: *Physics_2D_Service, link: *Body_Link_2D, id: P2.Body2D_Id, rb: *Rigid_Body_2D,
                    t: Transform, dt: float) {
    world := service.world;

    link.body = rb.*;

    moved := t.position != link.last_position || t.rotation != link.last_rotation;

    if rb.kind == .KINEMATIC {
        current := P2.body_position(world, id);

        P2.set_body_velocity(world, id, (truncate(t.position) - current) / dt);

        // The shortest way round to the target angle.
        delta := angle_of(t.rotation) - P2.body_angle(world, id);
        while delta > PI delta -= 2 * PI;
        while delta < -PI delta += 2 * PI;

        P2.set_body_angular_velocity(world, id, delta / dt);
    } else if moved {
        angle := angle_of(t.rotation);

        P2.set_body_transform(world, id, truncate(t.position), angle);
        link.prev_position = truncate(t.position);
        link.position = truncate(t.position);
        link.prev_angle = angle;
        link.angle = angle;
    }

    link.last_position = t.position;
    link.last_rotation = t.rotation;
}

// Writes dynamic bodies' poses to their transforms.
run_physics_2d_transforms :: (game: *Game) {
    service := physics_2d(game);
    world := service.world;
    alpha := ifx service.interpolate then clamp(game.time.alpha, 0, 1) else 1.0;

    for i: 0..P2.body_count(world) - 1 {
        id := P2.body_at(world, i);
        link := link_of_2d(service, id);

        if !link || link.body.kind != .DYNAMIC continue;

        t := get(*game.world, link.entity, Transform);
        if !t continue;

        write_pose_2d(t, mix(link.prev_position, link.position, alpha), mix(link.prev_angle, link.angle, alpha));
        link.last_position = t.position;
        link.last_rotation = t.rotation;
    }
}

// Draws the 2D world into the game's debug lines (at z = 0).
run_physics_2d_debug :: (game: *Game) {
    service := physics_2d(game);
    if service.debug_flags == 0 return;

    service.lines.count = 0;
    P2.debug_draw(service.world, *service.lines, service.debug_flags);
    for service.lines line(*game.debug, Vec3.{ it.a.x, it.a.y, 0 }, Vec3.{ it.b.x, it.b.y, 0 }, it.color);
}

#scope_file

Basic :: #import "Basic";
