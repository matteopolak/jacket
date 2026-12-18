// Particles: thousands of short-lived points that make fire, smoke, sparks and water.
//
// A `Particle_Emitter` component says what to emit and how the particles live: a rate and bursts,
// a shape to emit from, start values with random ranges, forces, curves over the particle's life,
// collision with a ground plane and a way to draw. The `particles` system (UPDATE) simulates every
// emitter; the renderer draws the particles as camera-facing quads after the opaque geometry.
//
// Particles live in structure-of-arrays pools, one pool per emitter, kept by the `particles`
// service. A pool is made the first time its emitter is seen and freed when the emitter goes. The
// simulation is deterministic: every emitter has its own random stream started from `seed`, so
// the same seed, transform and frame times always give the same particles (`particle_hash`).
// Pools are independent, so they are simulated on the job system; effects that cross pools
// (`sub_emitter`) are applied afterwards, in pool order.
//
// The emitter's axis is local +y: cones, hemispheres and fountains open upwards. The system
// follows the game's clock: it respects `game.time.scale` and stands still while paused. In the
// editor's scene view (not playing) emitters run in real time so they can be previewed.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// e := spawn_with(*game.world, Transform.{}, Particle_Emitter.{ rate = 100, lifetime_min = 1, lifetime_max = 1 });
// for 1..60 tick(game, 1.0 / 60);
// assert(particle_count(game, e) > 80);
// ```

// Where particles start.
Particle_Shape :: enum u8 {
    POINT; // from the origin, in every direction
    SPHERE; // inside (or on) a sphere, moving outwards
    HEMISPHERE; // the upper half of a sphere
    CONE; // from a disc, spreading by `shape_angle`
    BOX; // inside (or on) a box, moving up
    CIRCLE_EDGE; // on a circle in the xz plane, moving outwards
}

// The space particles move in.
Particle_Space :: enum u8 {
    LOCAL; // they follow the emitter when it moves
    WORLD; // they are left behind when it moves
}

// How particles are blended onto the image.
Particle_Blend :: enum u8 {
    ADDITIVE; // glowing: fire, sparks, magic
    ALPHA; // solid: smoke, dust
}

// The picture on each particle (all drawn by the engine, no image files).
Particle_Look :: enum u8 {
    SOFT; // a round, soft glow
    PUFF; // a cloud with an uneven edge
    SPARK; // a bright core with a short fall-off
}

// How a particle faces the camera.
Particle_Render_Mode :: enum u8 {
    BILLBOARD; // a square facing the camera
    STRETCHED; // a streak along the velocity
}

// The order particles of one emitter are drawn in.
Particle_Sort :: enum u8 {
    NONE; // storage order
    BY_DISTANCE; // far to near
    OLDEST_FIRST;
    YOUNGEST_FIRST;
}

// A one-off emission: `count` particles at `time` seconds, `cycles` times (0: forever), `interval`
// seconds apart.
Particle_Burst :: struct {
    time: float; @range(0,60)
    count: s32; @range(0,10000) // 0: this slot is unused
    cycles: s32 = 1; @range(0,100)
    interval: float = 0.5; @range(0.001,60)
}

// The most keys a curve or gradient has.
PARTICLE_KEYS :: 5;

// A value over a particle's life (time 0 to 1) in up to five keys, linear in between. With no
// keys it is not used.
Particle_Curve :: struct {
    count: s32; @range(0,5)
    times: [PARTICLE_KEYS] float;
    values: [PARTICLE_KEYS] float;
}

// A colour over a particle's life (time 0 to 1) in up to five keys, linear in between.
Particle_Gradient :: struct {
    count: s32 = 2; @range(0,5)
    times: [PARTICLE_KEYS] float = .[0, 1, 0, 0, 0];
    colors: [PARTICLE_KEYS] Color = .[.{ 1, 1, 1, 1 }, .{ 1, 1, 1, 0 }, .{}, .{}, .{}];
}

// Emits particles from the entity's place.
//
// ```jai
// emitter := Particle_Emitter.{ shape = .SPHERE, shape_radius = 0.5, rate = 20 };
// assert(emitter.playing && emitter.max_particles == 1000);
// ```
Particle_Emitter :: struct {
    playing: bool = true; // false: stop emitting (living particles finish)
    looping: bool = true;
    prewarm: bool; // a looping emitter starts as if it had already run one `duration`
    duration: float = 5; @range(0.1,60) // seconds per cycle
    max_particles: s32 = 1000; @range(1,100000)
    seed: u32 = 1; // the same seed gives the same particles

    // Emission.
    rate: float = 30; @range(0,5000) // particles per second
    bursts: [4] Particle_Burst;

    // Shape.
    shape: Particle_Shape = .CONE;
    shape_radius: float = 0.3; @range(0,20)
    shape_angle: float = 20; @range(0,90) // cone: degrees from up at the rim
    shape_size: Vec3 = .{ 1, 1, 1 }; @range(0,50) // box: full size
    shape_surface_only: bool; // emit from the surface, not the inside
    direction_randomness: float; @range(0,1) // 1: every direction is random

    // Start values: each is picked between its min and max.
    lifetime_min: float = 1; @range(0.01,60)
    lifetime_max: float = 1.5; @range(0.01,60)
    speed_min: float = 1; @range(0,100)
    speed_max: float = 2; @range(0,100)
    size_min: float = 0.2; @range(0.001,20)
    size_max: float = 0.3; @range(0.001,20)
    rotation_min: float; @range(-360,360) // degrees
    rotation_max: float; @range(-360,360)
    spin_min: float; @range(-720,720) // degrees per second
    spin_max: float; @range(-720,720)
    color_a: Color = .{ 1, 1, 1, 1 }; // each particle blends between the two
    color_b: Color = .{ 1, 1, 1, 1 };
    intensity: float = 1; @range(0,50) // multiplies colour (above 1 glows)

    // Motion.
    space: Particle_Space;
    gravity_scale: float; @range(-5,5) // times 9.81 m/s² downwards
    drag: float; @range(0,10)
    noise_strength: float; @range(0,50) // turbulence: acceleration from value noise
    noise_frequency: float = 0.5; @range(0.01,10)
    noise_speed: float; @range(0,10) // how fast the noise field drifts
    velocity_over_lifetime: Vec3; @range(-50,50) // a drift added to every particle
    speed_over_lifetime: Particle_Curve; // multiplies velocity
    rotation_speed_scale: float = 1; @range(0,10)

    // Over a particle's life.
    size_over_lifetime: Particle_Curve; // multiplies size
    color_over_lifetime: Particle_Gradient; // multiplies colour

    // Collision with the horizontal plane `collision_plane_y` (world space; needs `.WORLD` space).
    collide: bool;
    collision_plane_y: float; @range(-1000,1000)
    bounce: float = 0.4; @range(0,1)
    dampen: float = 0.1; @range(0,1) // slide lost on each hit
    lifetime_loss: float; @range(0,1) // share of its life a particle loses on each hit

    // When a particle dies, `sub_emitter` (another emitter) emits `sub_count` particles there.
    sub_emitter: Entity;
    sub_count: s32 = 3; @range(0,100)

    // Drawing.
    blend: Particle_Blend = .ADDITIVE;
    look: Particle_Look;
    render_mode: Particle_Render_Mode;
    stretch: float = 0.06; @range(0,2) // streak length per m/s of speed
    sorting: Particle_Sort;
    soft_distance: float; @range(0,5) // fade out near surfaces (0: off)

    pool: s32 = -1; @hidden // the particle pool, set by the engine
}

// A ready-made look.
Particle_Preset :: enum u8 {
    FIRE;
    SMOKE;
    SPARKS;
    FOUNTAIN;
}

// Work counted by the particle system, for tests and the profiler.
Particle_Stats :: struct {
    spawned: s64;
    died: s64;
    dropped: s64; // spawns refused because the pool was full
    simulated: s64; // particle steps taken
    collisions: s64;
    pools: s64; // pools in use
    alive: s64;
    jobs: s64; // pools simulated in parallel jobs
    sub_spawned: s64; // particles made by sub-emitters
}

// The emitter's current particle count (0 before its first update).
particle_count :: (game: *Game, e: Entity) -> s64 {
    pool := pool_of(game, e);
    if !pool return 0;
    return pool.count;
}

// Emits `count` particles now, whatever the rate and bursts say.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// e := spawn_with(*game.world, Transform.{}, Particle_Emitter.{ rate = 0 });
// tick(game, 1.0 / 60);
// emit_burst(game, e, 25);
// assert(particle_count(game, e) == 25);
// ```
emit_burst :: (game: *Game, e: Entity, count: s32) {
    pool := pool_of(game, e);
    if !pool return;

    pool.config = get(*game.world, e, Particle_Emitter).*;
    for 1..count spawn_particle(pool, 0, 0.5);
}

// Starts the emitter's clock again (bursts fire again; living particles stay).
restart_particles :: (game: *Game, e: Entity) {
    pool := pool_of(game, e);
    if pool pool.restart = true;
}

// Removes every particle the emitter has.
clear_particles :: (game: *Game, e: Entity) {
    pool := pool_of(game, e);
    if pool pool.count = 0;
}

// The emitter's pool of particles, for inspecting them (null before its first update). The arrays
// `px`.. `ca` hold the particles `0..count-1`; do not change them.
particle_pool :: (game: *Game, e: Entity) -> *Particle_Pool {
    return pool_of(game, e);
}

// The state of the particle service: totals since the game started.
particle_stats :: (game: *Game) -> Particle_Stats {
    service := find_service(game, "particles");
    if !service return .{};
    return (cast(*Particle_Service) service).stats;
}

// A hash of every living particle (position, velocity, age) in pool order. Equal hashes mean the
// same simulation; tests use it to check determinism.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// spawn_with(*game.world, Transform.{}, Particle_Emitter.{ seed = 7 });
// for 1..30 tick(game, 1.0 / 60);
// assert(particle_hash(game) != 0);
// ```
particle_hash :: (game: *Game) -> u64 {
    service := cast(*Particle_Service) find_service(game, "particles");
    hash: u64 = 0xcbf29ce484222325;

    if !service return hash;

    for pool: service.pools {
        if !pool.in_use continue;
        hash = hash_pool(hash, pool);
    }

    return hash;
}

// `particle_hash` for one emitter.
particle_hash :: (game: *Game, e: Entity) -> u64 {
    hash: u64 = 0xcbf29ce484222325;
    pool := pool_of(game, e);
    if pool hash = hash_pool(hash, pool);
    return hash;
}

// An emitter entity at `position`.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// e := spawn_particles(game, .FIRE, .{ 0, 0, 0 });
// assert(has(*game.world, e, Particle_Emitter));
// ```
spawn_particles :: (game: *Game, preset: Particle_Preset, position := Vec3.{}) -> Entity {
    return spawn_with(*game.world, Transform.{ position = position }, particle_preset(preset));
}

// The emitter settings of a preset, to use as they are or to start from.
particle_preset :: (preset: Particle_Preset) -> Particle_Emitter {
    e: Particle_Emitter;

    if preset == {
        case .FIRE;
            e.rate = 60;
            e.shape = .CONE;
            e.shape_radius = 0.25;
            e.shape_angle = 8;
            e.lifetime_min = 0.6;
            e.lifetime_max = 1.1;
            e.speed_min = 0.8;
            e.speed_max = 1.6;
            e.size_min = 0.6;
            e.size_max = 0.95;
            e.spin_min = -40;
            e.spin_max = 40;
            e.color_a = .{ 1, 0.55, 0.12, 1 };
            e.color_b = .{ 1, 0.25, 0.05, 1 };
            e.intensity = 1.6;
            e.noise_strength = 2.5;
            e.noise_frequency = 1.2;
            e.noise_speed = 0.8;
            e.size_over_lifetime = .{ 3, .[0, 0.3, 1, 0, 0], .[0.5, 1, 0.1, 0, 0] };
            e.color_over_lifetime = .{ 3, .[0, 0.5, 1, 0, 0], .[.{ 1, 0.9, 0.5, 1 }, .{ 1, 0.4, 0.1, 0.8 }, .{ 0.4, 0.05, 0.02, 0 }, .{}, .{}] };
            e.blend = .ADDITIVE;
            e.look = .SOFT;

        case .SMOKE;
            e.rate = 14;
            e.shape = .CONE;
            e.shape_radius = 0.2;
            e.shape_angle = 12;
            e.lifetime_min = 3;
            e.lifetime_max = 5;
            e.speed_min = 0.5;
            e.speed_max = 0.9;
            e.size_min = 0.6;
            e.size_max = 1;
            e.spin_min = -20;
            e.spin_max = 20;
            e.color_a = .{ 0.22, 0.22, 0.23, 1 };
            e.color_b = .{ 0.38, 0.38, 0.4, 1 };
            e.noise_strength = 1.2;
            e.noise_frequency = 0.4;
            e.noise_speed = 0.3;
            e.drag = 0.4;
            e.size_over_lifetime = .{ 2, .[0, 1, 0, 0, 0], .[0.5, 2.6, 0, 0, 0] };
            e.color_over_lifetime = .{ 3, .[0, 0.2, 1, 0, 0], .[.{ 1, 1, 1, 0 }, .{ 1, 1, 1, 0.55 }, .{ 1, 1, 1, 0 }, .{}, .{}] };
            e.blend = .ALPHA;
            e.look = .PUFF;
            e.sorting = .BY_DISTANCE;

        case .SPARKS;
            e.rate = 0;
            e.bursts[0] = .{ time = 0, count = 40, cycles = 0, interval = 1.2 };
            e.shape = .SPHERE;
            e.shape_radius = 0.05;
            e.lifetime_min = 0.6;
            e.lifetime_max = 1.4;
            e.speed_min = 3;
            e.speed_max = 7;
            e.size_min = 0.05;
            e.size_max = 0.09;
            e.color_a = .{ 1, 0.8, 0.35, 1 };
            e.color_b = .{ 1, 0.55, 0.15, 1 };
            e.intensity = 3;
            e.space = .WORLD;
            e.gravity_scale = 1;
            e.drag = 0.3;
            e.collide = true;
            e.bounce = 0.45;
            e.dampen = 0.3;
            e.render_mode = .STRETCHED;
            e.stretch = 0.05;
            e.color_over_lifetime = .{ 2, .[0, 1, 0, 0, 0], .[.{ 1, 1, 1, 1 }, .{ 1, 0.4, 0.2, 0 }, .{}, .{}, .{}] };
            e.blend = .ADDITIVE;
            e.look = .SPARK;

        case .FOUNTAIN;
            e.rate = 220;
            e.shape = .CONE;
            e.shape_radius = 0.05;
            e.shape_angle = 9;
            e.lifetime_min = 1.6;
            e.lifetime_max = 2;
            e.speed_min = 5.5;
            e.speed_max = 6.5;
            e.size_min = 0.13;
            e.size_max = 0.2;
            e.color_a = .{ 0.55, 0.8, 1, 0.9 };
            e.color_b = .{ 0.8, 0.92, 1, 0.9 };
            e.intensity = 1.2;
            e.space = .WORLD;
            e.gravity_scale = 1;
            e.collide = true;
            e.bounce = 0.25;
            e.dampen = 0.5;
            e.lifetime_loss = 0.25;
            e.blend = .ALPHA;
            e.look = .SOFT;
            e.color_over_lifetime = .{ 2, .[0, 1, 0, 0, 0], .[.{ 1, 1, 1, 1 }, .{ 1, 1, 1, 0.25 }, .{}, .{}, .{}] };
    }

    return e;
}

// The value of a curve at `t` (0 to 1), or `fallback` when it has no keys.
//
// ```jai
// curve := Particle_Curve.{ 2, .[0, 1, 0, 0, 0], .[1, 3, 0, 0, 0] };
// assert(evaluate_curve(curve, 0.5, 1) == 2);
// assert(evaluate_curve(.{}, 0.5, 7) == 7);
// ```
evaluate_curve :: (curve: Particle_Curve, t: float, fallback: float) -> float {
    n := min(curve.count, PARTICLE_KEYS);
    if n <= 0 return fallback;
    if t <= curve.times[0] return curve.values[0];

    for i: 1..n - 1 {
        if t <= curve.times[i] {
            span := curve.times[i] - curve.times[i - 1];
            f := ifx span > 0.000001 then (t - curve.times[i - 1]) / span else 1.0;
            return curve.values[i - 1] + (curve.values[i] - curve.values[i - 1]) * f;
        }
    }

    return curve.values[n - 1];
}

// The colour of a gradient at `t` (0 to 1); white when it has no keys.
//
// ```jai
// gradient := Particle_Gradient.{};
// assert(evaluate_gradient(gradient, 0).a == 1);
// assert(evaluate_gradient(gradient, 1).a == 0);
// ```
evaluate_gradient :: (gradient: Particle_Gradient, t: float) -> Color {
    n := min(gradient.count, PARTICLE_KEYS);
    if n <= 0 return .{ 1, 1, 1, 1 };
    if t <= gradient.times[0] return gradient.colors[0];

    for i: 1..n - 1 {
        if t <= gradient.times[i] {
            span := gradient.times[i] - gradient.times[i - 1];
            f := ifx span > 0.000001 then (t - gradient.times[i - 1]) / span else 1.0;
            a := gradient.colors[i - 1];
            b := gradient.colors[i];

            return a + (b - a) * f;
        }
    }

    return gradient.colors[n - 1];
}

// Smooth value noise in [-1, 1) at a point, from `Extensions/Noise`: the same on every machine.
//
// ```jai
// a := value_noise(Vec3.{ 1.5, 2.5, 3.5 });
// assert(a == value_noise(Vec3.{ 1.5, 2.5, 3.5 }));
// assert(a >= -1 && a < 1);
// ```
value_noise :: (p: Vec3) -> float {
    return Noise_Module.value_noise(*particle_noise, p);
}

// The service every particle pool belongs to.
Particle_Service :: struct {
    pools: [..] *Particle_Pool;
    stats: Particle_Stats;
    last_real_time: float64;
    frame: s64;
}

// The living particles of one emitter, one array per property.
Particle_Pool :: struct {
    owner: Entity;
    in_use: bool;
    touched: s64; // the service frame that last saw the emitter

    // This frame's input, copied from the emitter and its entity.
    config: Particle_Emitter;
    position: Vec3; // the emitter's place in the world
    rotation: Quat = .{ 0, 0, 0, 1 };
    scale: Vec3 = .{ 1, 1, 1 };
    previous: Vec3;
    has_previous: bool;
    frame_dt: float;
    time_seconds: float; // the game's clock, for moving noise

    // The emitter's clock.
    rng: Prng;
    time: float;
    accumulator: float;
    finished: bool;
    started: bool;
    was_playing: bool;
    restart: bool;
    burst_fired: [4] s32;

    // Particles 0..count-1 are alive.
    count: s64;
    capacity: s64;
    px: [] float;
    py: [] float;
    pz: [] float;
    vx: [] float;
    vy: [] float;
    vz: [] float;
    age: [] float;
    life: [] float;
    size: [] float;
    rotation_angle: [] float; // radians
    spin: [] float; // radians per second
    cr: [] float;
    cg: [] float;
    cb: [] float;
    ca: [] float;

    // Deaths this frame whose position a sub-emitter wants.
    deaths: [..] Particle_Death;

    // What happened this frame, added to the service afterwards.
    frame_stats: Particle_Stats;
}

// Where and how a particle died, in world space.
Particle_Death :: struct {
    position: Vec3;
}

// The system: runs every emitter once per frame. Added by `create_game`.
run_particles :: (game: *Game) {
    profile_zone("particles");

    service := particle_service(game);
    world := *game.world;

    service.frame += 1;

    // The clock: the game's, or the real frame time while the editor is not playing.
    real := game.time.real_time;
    real_dt := cast(float) min(real - service.last_real_time, 0.1);

    service.last_real_time = real;

    dt := game.time.dt;
    if game.state == .EDITING dt = real_dt;

    dt = min(dt, 0.1);

    active: [..] *Particle_Pool;
    active.allocator = temp;

    for view: query(world, .[Particle_Emitter, Transform]) {
        emitters := column(view, Particle_Emitter);
        ids := entities(view);

        for *emitter, i: emitters {
            e := ids[i];
            if has(world, e, Editor_Only) && game.state != .EDITING continue;

            pool := claim_pool(service, e, emitter);
            if !pool continue;

            pool.touched = service.frame;
            pool.config = emitter.*;
            read_placement(world, e, pool);
            pool.frame_dt = dt;
            pool.time_seconds = cast(float) game.time.real_time;
            array_add(*active, pool);
        }
    }

    // Free the pools whose emitter is gone.
    for service.pools {
        if it.in_use && it.touched != service.frame {
            it.in_use = false;
            it.count = 0;
            it.owner = NO_ENTITY;
        }
    }

    // Pools do not share anything, so their order and thread do not matter.
    service.stats.jobs += active.count;
    for_each_parallel(*game.jobs, active, (pool: **Particle_Pool) {
        update_pool(pool.*);
    }, batch = 1);

    // Sub-emitters: serial, in pool order.
    for pool: active {
        for death: pool.deaths {
            target := pool.config.sub_emitter;
            if !alive(world, target) || target == pool.owner continue;

            emitter := get(world, target, Particle_Emitter);
            if !emitter || emitter.pool < 0 continue;

            other := service.pools[emitter.pool];
            if !other.in_use || other.owner != target continue;

            for 1..pool.config.sub_count {
                spawn_particle(other, 0, 0.5, *death.position);
                service.stats.sub_spawned += 1;
            }
        }

        pool.deaths.count = 0;
    }

    stats := *service.stats;
    stats.pools = 0;
    stats.alive = 0;
    step_total: s64;

    for pool: service.pools {
        if !pool.in_use continue;

        stats.pools += 1;
        stats.alive += pool.count;
        stats.spawned += pool.frame_stats.spawned;
        stats.died += pool.frame_stats.died;
        stats.dropped += pool.frame_stats.dropped;
        stats.simulated += pool.frame_stats.simulated;
        stats.collisions += pool.frame_stats.collisions;
        step_total += pool.frame_stats.simulated;
        count(.PARTICLES_SPAWNED, pool.frame_stats.spawned);
        pool.frame_stats = .{};
    }

    count(.PARTICLES_SIMULATED, step_total);
    set_counter(.PARTICLES_ALIVE, stats.alive);
}

// Frees the service's pools (run when the game is destroyed).
close_particles :: (game: *Game, data: *void) {
    service := cast(*Particle_Service) data;

    for service.pools {
        free_pool_storage(it);
        array_free(it.deaths);
        Basic.free(it);
    }

    array_free(service.pools);
    Basic.free(service);
}

#scope_module

// The service, made on first use.
particle_service :: (game: *Game) -> *Particle_Service {
    found := find_service(game, "particles");
    if found return cast(*Particle_Service) found;

    service := New(Particle_Service);

    add_service(game, "particles", service, close_particles);

    return service;
}

// The pool an emitter entity uses, or null if it has none yet.
pool_of :: (game: *Game, e: Entity) -> *Particle_Pool {
    service := cast(*Particle_Service) find_service(game, "particles");
    if !service return null;

    emitter := get(*game.world, e, Particle_Emitter);
    if !emitter || emitter.pool < 0 || emitter.pool >= service.pools.count return null;

    pool := service.pools[emitter.pool];
    if !pool.in_use || pool.owner != e return null;

    return pool;
}

#scope_file

Basic :: #import "Basic";
Sort :: #import "Sort";

// The noise field particles drift through.
particle_noise := #run Noise_Module.make_noise();

GRAVITY :: 9.81;
PREWARM_STEP :: 1.0 / 30;
MAX_PARTICLES :: 100000;

// Arrays the pool holds, as pointers to slices, so they can be allocated and freed in one loop.
pool_arrays :: (pool: *Particle_Pool) -> [15] *[] float {
    return .[*pool.px, *pool.py, *pool.pz, *pool.vx, *pool.vy, *pool.vz, *pool.age, *pool.life, *pool.size,
              *pool.rotation_angle, *pool.spin, *pool.cr, *pool.cg, *pool.cb, *pool.ca];
}

free_pool_storage :: (pool: *Particle_Pool) {
    arrays := pool_arrays(pool);

    for a: 0..14 {
        if arrays[a].count Basic.free(arrays[a].data);
        arrays[a].* = .[];
    }

    pool.capacity = 0;
    pool.count = 0;
}

// Gives the pool room for `capacity` particles (at least 1), keeping nothing.
allocate_pool_storage :: (pool: *Particle_Pool, capacity: s64) {
    free_pool_storage(pool);

    pool.capacity = clamp(capacity, 1, MAX_PARTICLES);
    arrays := pool_arrays(pool);
    for a: 0..14 arrays[a].* = NewArray(pool.capacity, float);

    array_reserve(*pool.deaths, pool.capacity);
}

// The pool for an emitter entity, found or made. Null when there is no room for one.
claim_pool :: (service: *Particle_Service, e: Entity, emitter: *Particle_Emitter) -> *Particle_Pool {
    // The emitter may carry a pool index copied from another entity: only the owner counts.
    if emitter.pool >= 0 && emitter.pool < service.pools.count {
        pool := service.pools[emitter.pool];
        if pool.in_use && pool.owner == e {
            wanted := clamp(cast(s64) emitter.max_particles, 1, MAX_PARTICLES);
            if pool.capacity != wanted resize_pool(pool, wanted);
            return pool;
        }
    }

    pool: *Particle_Pool;

    for service.pools if !it.in_use {
        pool = it;
        emitter.pool = cast(s32) it_index;
        break;
    }

    if !pool {
        pool = New(Particle_Pool);
        array_add(*service.pools, pool);
        emitter.pool = cast(s32) service.pools.count - 1;
    }

    wanted := clamp(cast(s64) emitter.max_particles, 1, MAX_PARTICLES);
    if pool.capacity != wanted allocate_pool_storage(pool, wanted);

    reset_pool(pool, e, emitter);

    return pool;
}

// Resizes a pool, keeping its living particles (as many as fit).
resize_pool :: (pool: *Particle_Pool, capacity: s64) {
    old := pool_arrays(pool);
    kept := min(pool.count, capacity);

    saved: [15][] float;

    for a: 0..14 {
        saved[a] = old[a].*;
        old[a].* = .[];
    }

    pool.capacity = clamp(capacity, 1, MAX_PARTICLES);
    arrays := pool_arrays(pool);

    for a: 0..14 {
        arrays[a].* = NewArray(pool.capacity, float);
        for i: 0..kept - 1 arrays[a].*[i] = saved[a][i];
    }

    for a: 0..14 if saved[a].count Basic.free(saved[a].data);

    array_reset(*pool.deaths);
    array_reserve(*pool.deaths, pool.capacity);
    pool.count = kept;
}

// Starts a pool for an emitter: a fresh clock and random stream.
reset_pool :: (pool: *Particle_Pool, e: Entity, emitter: *Particle_Emitter) {
    pool.owner = e;
    pool.in_use = true;
    pool.count = 0;
    pool.time = 0;
    pool.accumulator = 0;
    pool.finished = false;
    pool.started = false;
    pool.was_playing = false;
    pool.restart = false;
    pool.has_previous = false;
    pool.burst_fired = .[0, 0, 0, 0];
    pool.deaths.count = 0;
    pool.frame_stats = .{};

    state := (cast(u64) emitter.seed + 1) * 0x9E37_79B9_7F4A_7C15;

    pool.rng.state = ifx state != 0 then state else 0x9E37_79B9_7F4A_7C15;
}

// The emitter entity's place in the world. Unparented entities use their own transform; children
// use the scene graph's matrix of the last frame.
read_placement :: (world: *World, e: Entity, pool: *Particle_Pool) {
    t: Transform;

    if has(world, e, Parent) {
        matrix := get(world, e, World_Matrix);
        if matrix t = matrix.transform;
        else t = get(world, e, Transform).*;
    } else {
        t = get(world, e, Transform).*;
    }

    pool.previous = ifx pool.has_previous then pool.position else t.position;
    pool.has_previous = true;
    pool.position = t.position;
    pool.rotation = t.rotation;
    pool.scale = t.scale;
}

// Advances one emitter by this frame's time.
update_pool :: (pool: *Particle_Pool) {
    c := *pool.config;

    if pool.restart || (c.playing && !pool.was_playing && pool.started) {
        pool.restart = false;
        pool.time = 0;
        pool.accumulator = 0;
        pool.finished = false;
        pool.burst_fired = .[0, 0, 0, 0];
    }

    pool.was_playing = c.playing;

    if !pool.started {
        pool.started = true;

        if c.prewarm && c.looping {
            steps := cast(s64) ceil(c.duration / PREWARM_STEP);
            for 1..steps {
                pool.previous = pool.position;
                advance(pool, PREWARM_STEP);
            }

            pool.deaths.count = 0;
            pool.frame_stats = .{};
        }
    }

    if pool.frame_dt > 0 advance(pool, pool.frame_dt);
}

// One time step: move the living, then emit.
advance :: (pool: *Particle_Pool, dt: float) {
    step_particles(pool, 0, dt);

    c := *pool.config;
    if !c.playing || pool.finished return;

    // Bursts due before this step ends, then the wrap or the end of the cycle.
    new_time := pool.time + dt;

    fire_bursts(pool, min(new_time, c.duration));

    emit_until := dt;

    if new_time >= c.duration {
        if c.looping {
            pool.time = new_time - c.duration;
            pool.burst_fired = .[0, 0, 0, 0];
            fire_bursts(pool, pool.time);
        } else {
            emit_until = max(c.duration - pool.time, 0);
            pool.time = c.duration;
            pool.finished = true;
        }
    } else {
        pool.time = new_time;
    }

    // Steady emission, with each particle given the time it has already lived this step.
    pool.accumulator += c.rate * emit_until;
    n := cast(s64) pool.accumulator;

    pool.accumulator -= n;

    for k: 0..n - 1 {
        fraction := (cast(float) k + 0.5) / n;
        spawn_particle(pool, dt * (1 - fraction), fraction);
    }
}

// Fires every burst whose time has come (up to `limit` seconds into the cycle).
fire_bursts :: (pool: *Particle_Pool, limit: float) {
    for *burst, i: pool.config.bursts {
        if burst.count <= 0 continue;

        interval := max(burst.interval, 0.001);
        while (burst.cycles == 0 || pool.burst_fired[i] < burst.cycles) && burst.time + pool.burst_fired[i] * interval <= limit {
            for 1..burst.count spawn_particle(pool, 0, 1);
            pool.burst_fired[i] += 1;
        }
    }
}

// Makes one particle. It starts `age_step` seconds into its life (emitted earlier in the frame);
// `fraction` says how far through the frame that was, to place it along a moving emitter. With
// `origin`, the particle starts there (world space) instead of at the emitter.
spawn_particle :: (pool: *Particle_Pool, age_step: float, fraction: float, origin: *Vec3 = null) {
    c := *pool.config;

    if pool.count >= pool.capacity {
        pool.frame_stats.dropped += 1;
        return;
    }

    rng := *pool.rng;
    offset, direction := sample_shape(c, rng);

    speed := next_range(rng, c.speed_min, max(c.speed_min, c.speed_max));
    life := next_range(rng, c.lifetime_min, max(c.lifetime_min, c.lifetime_max));
    size := next_range(rng, c.size_min, max(c.size_min, c.size_max));
    angle := radians(next_range(rng, c.rotation_min, max(c.rotation_min, c.rotation_max)));
    spin := radians(next_range(rng, c.spin_min, max(c.spin_min, c.spin_max))) * c.rotation_speed_scale;
    mix := next_float(rng);
    color := c.color_a + (c.color_b - c.color_a) * mix;

    // Position and velocity in the pool's space.
    scaled := Vec3.{ offset.x * pool.scale.x, offset.y * pool.scale.y, offset.z * pool.scale.z };
    position, velocity: Vec3;

    if c.space == .WORLD {
        base := pool.previous + (pool.position - pool.previous) * fraction;
        if origin base = origin.*;
        position = base + pool.rotation * scaled;
        velocity = pool.rotation * (direction * speed);
    } else {
        position = ifx origin then local_from_world(pool, origin.*) + scaled else scaled;
        velocity = direction * speed;
    }

    i := pool.count;

    pool.count += 1;
    pool.px[i] = position.x;
    pool.py[i] = position.y;
    pool.pz[i] = position.z;
    pool.vx[i] = velocity.x;
    pool.vy[i] = velocity.y;
    pool.vz[i] = velocity.z;
    pool.age[i] = 0;
    pool.life[i] = max(life, 0.001);
    pool.size[i] = size;
    pool.rotation_angle[i] = angle;
    pool.spin[i] = spin;
    pool.cr[i] = color.r;
    pool.cg[i] = color.g;
    pool.cb[i] = color.b;
    pool.ca[i] = color.a;
    pool.frame_stats.spawned += 1;

    if age_step > 0 step_particles(pool, i, age_step);
}

local_from_world :: (pool: *Particle_Pool, p: Vec3) -> Vec3 {
    d := conjugate(pool.rotation) * (p - pool.position);
    return .{ d.x / max(abs(pool.scale.x), 0.0001), d.y / max(abs(pool.scale.y), 0.0001), d.z / max(abs(pool.scale.z), 0.0001) };
}

// A point and a direction (unit length) in the emitter's space, picked at random.
sample_shape :: (c: *Particle_Emitter, rng: *Prng) -> position: Vec3, direction: Vec3 {
    position: Vec3;
    direction := Vec3.{ 0, 1, 0 };

    if c.shape == {
        case .POINT;
            direction = random_unit(rng);

        case .SPHERE;
            direction = random_unit(rng);
            radius := ifx c.shape_surface_only then c.shape_radius else c.shape_radius * cbrt(next_float(rng));

            position = direction * radius;

        case .HEMISPHERE;
            direction = random_unit(rng);
            if direction.y < 0 direction.y = -direction.y;

            radius := ifx c.shape_surface_only then c.shape_radius else c.shape_radius * cbrt(next_float(rng));

            position = direction * radius;

        case .CONE;
            around := next_float(rng) * 2 * PI;
            along := ifx c.shape_surface_only then 1.0 else sqrt(next_float(rng));
            ring := Vec3.{ cos(around), 0, sin(around) };

            position = ring * (c.shape_radius * along);
            tilt := radians(c.shape_angle) * ifx c.shape_radius > 0.00001 then along else next_float(rng);

            direction = ring * sin(tilt) + Vec3.{ 0, cos(tilt), 0 };

        case .BOX;
            position = .{ (next_float(rng) - 0.5) * c.shape_size.x, (next_float(rng) - 0.5) * c.shape_size.y, (next_float(rng) - 0.5) * c.shape_size.z };

            if c.shape_surface_only {
                face := next_int(rng, 0, 5);
                half := c.shape_size * 0.5;
                sign: float = ifx face % 2 == 0 then 1 else -1;

                if face / 2 == 0 position.x = sign * half.x;
                else if face / 2 == 1 position.y = sign * half.y;
                else position.z = sign * half.z;
            }

        case .CIRCLE_EDGE;
            around := next_float(rng) * 2 * PI;

            direction = .{ cos(around), 0, sin(around) };
            position = direction * c.shape_radius;
    }

    if c.direction_randomness > 0 {
        direction = normalize_or_zero(direction + (random_unit(rng) - direction) * c.direction_randomness);
    }

    return position, direction;
}

// A random direction, even over the sphere.
random_unit :: (rng: *Prng) -> Vec3 {
    z := next_range(rng, -1, 1);
    around := next_float(rng) * 2 * PI;
    ring := sqrt(max(1 - z * z, 0));
    return .{ ring * cos(around), z, ring * sin(around) };
}

// Moves particles `first..count-1` forward by `dt`. Particles that reach the end of their life go
// (the last one takes the slot, so order depends only on the simulation).
step_particles :: (pool: *Particle_Pool, first: s64, dt: float) {
    c := *pool.config;
    world_space := c.space == .WORLD;
    want_deaths := c.sub_emitter.generation != 0;

    // Gravity is a world direction; local particles feel it in the emitter's space.
    gravity := Vec3.{ 0, -GRAVITY * c.gravity_scale, 0 };

    if !world_space gravity = conjugate(pool.rotation) * gravity;

    drag := max(1 - c.drag * dt, 0);
    drift := c.velocity_over_lifetime;
    collide := c.collide && world_space;

    i := first;

    while i < pool.count {
        pool.age[i] += dt;
        pool.frame_stats.simulated += 1;
        age := pool.age[i];

        if age >= pool.life[i] {
            if want_deaths && pool.deaths.count < pool.deaths.allocated {
                p := Vec3.{ pool.px[i], pool.py[i], pool.pz[i] };
                array_add(*pool.deaths, .{ ifx world_space then p else world_from_local(pool, p) });
            }

            pool.frame_stats.died += 1;
            remove_particle(pool, i);
            continue;
        }

        t := age / pool.life[i];
        p := Vec3.{ pool.px[i], pool.py[i], pool.pz[i] };
        v := Vec3.{ pool.vx[i], pool.vy[i], pool.vz[i] };

        acceleration := gravity;

        if c.noise_strength > 0 {
            q := p * c.noise_frequency + Vec3.{ 0, 0, 1 } * (pool.time_seconds * c.noise_speed);
            acceleration += noise_vector(q) * c.noise_strength;
        }

        v += acceleration * dt;
        v = v * drag;

        multiplier := evaluate_curve(c.speed_over_lifetime, t, 1);

        p += (v * multiplier + drift) * dt;
        pool.rotation_angle[i] += pool.spin[i] * dt;

        if collide && p.y < c.collision_plane_y && v.y < 0 {
            p.y = c.collision_plane_y;
            v.y = -v.y * c.bounce;
            if abs(v.y) < 0.15 v.y = 0;

            v.x *= 1 - c.dampen;
            v.z *= 1 - c.dampen;
            pool.age[i] += pool.life[i] * c.lifetime_loss;
            pool.frame_stats.collisions += 1;
        }

        pool.px[i] = p.x;
        pool.py[i] = p.y;
        pool.pz[i] = p.z;
        pool.vx[i] = v.x;
        pool.vy[i] = v.y;
        pool.vz[i] = v.z;
        i += 1;
    }
}

world_from_local :: (pool: *Particle_Pool, p: Vec3) -> Vec3 {
    scaled := Vec3.{ p.x * pool.scale.x, p.y * pool.scale.y, p.z * pool.scale.z };
    return pool.position + pool.rotation * scaled;
}

// Removes particle `i` by moving the last one into its place.
remove_particle :: (pool: *Particle_Pool, i: s64) {
    last := pool.count - 1;

    if i != last {
        arrays := pool_arrays(pool);
        for a: 0..14 arrays[a].*[i] = arrays[a].*[last];
    }

    pool.count = last;
}

// Three decorrelated noise values: a turbulence vector.
noise_vector :: (p: Vec3) -> Vec3 {
    return .{ value_noise(p), value_noise(p + Vec3.{ 31.4, 17.1, 5.7 }), value_noise(p + Vec3.{ 9.2, 47.3, 11.9 }) };
}

// The cube root of a number in [0, 1], for even spread through a sphere.
cbrt :: (x: float) -> float {
    return pow(x, 1.0 / 3.0);
}

// FNV-1a over the bits of a pool's particles.
hash_pool :: (seed: u64, pool: *Particle_Pool) -> u64 {
    hash := seed;
    mix :: (hash: u64, bits: u32) -> u64 {
        return (hash ^ cast(u64) bits) * 0x100000001b3;
    }

    hash = mix(hash, cast,no_check(u32) pool.count);
    arrays := pool_arrays(pool);

    for i: 0..pool.count - 1 {
        for a: 0..8 {
            value := arrays[a].*[i];
            hash = mix(hash, <<cast(*u32) *value);
        }
    }

    return hash;
}
