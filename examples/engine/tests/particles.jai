// Particles: emission, lifetimes, forces, collision, determinism and the render path. The
// simulation tests are headless and count particles; the render tests read pixels back.

#import "Basic";
Particles_Basic :: #import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
Particles_Engine :: #import,dir "../modules/Engine";

particles_game :: (threads: s64 = 0) -> *Game {
    return create_game(.{ window = false, threads = threads });
}

// An emitter that only does what a test asks: no rate, one second of life, no spread.
particles_quiet :: () -> Particle_Emitter {
    e: Particle_Emitter;
    e.rate = 0;
    e.lifetime_min = 1;
    e.lifetime_max = 1;
    e.speed_min = 0;
    e.speed_max = 0;
    e.shape = .POINT;

    return e;
}

particles_run :: (game: *Game, seconds: float) {
    for 1..cast(s64) (seconds * 60 + 0.5) tick(game, 1.0 / 60);
}

rate_makes_particles_per_second :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.rate = 60;
    emitter.lifetime_min = 10;
    emitter.lifetime_max = 10;
    e := spawn_with(*game.world, Transform.{}, emitter);

    particles_run(game, 1);
    assert(particle_count(game, e) == 60 || particle_count(game, e) == 59, "got %", particle_count(game, e));
    particles_run(game, 1);
    assert(particle_count(game, e) >= 119, "got %", particle_count(game, e));
    stats := particle_stats(game);

    assert(stats.spawned == stats.alive + stats.died);
} @test

bursts_fire_on_time_and_repeat :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.lifetime_min = 100;
    emitter.lifetime_max = 100;
    emitter.bursts[0] = .{ time = 0.5, count = 10, cycles = 3, interval = 0.5 };
    e := spawn_with(*game.world, Transform.{}, emitter);

    particles_run(game, 0.4);
    assert(particle_count(game, e) == 0);
    particles_run(game, 0.2);
    assert(particle_count(game, e) == 10, "got %", particle_count(game, e));
    particles_run(game, 0.5);
    assert(particle_count(game, e) == 20, "got %", particle_count(game, e));
    particles_run(game, 3);
    assert(particle_count(game, e) == 30, "three cycles, got %", particle_count(game, e));
} @test

lifetimes_expire :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.lifetime_min = 0.5;
    emitter.lifetime_max = 0.5;
    emitter.bursts[0] = .{ time = 0, count = 12 };
    e := spawn_with(*game.world, Transform.{}, emitter);

    particles_run(game, 0.3);
    assert(particle_count(game, e) == 12);
    particles_run(game, 0.4);
    assert(particle_count(game, e) == 0);
    assert(particle_stats(game).died == 12);
} @test

non_looping_emitters_stop :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.rate = 60;
    emitter.looping = false;
    emitter.duration = 0.5;
    emitter.lifetime_min = 100;
    emitter.lifetime_max = 100;
    e := spawn_with(*game.world, Transform.{}, emitter);

    particles_run(game, 2);
    count := particle_count(game, e);

    assert(count >= 29 && count <= 30, "half a second of 60 per second, got %", count);

    // Playing again starts a new cycle.
    restart_particles(game, e);
    particles_run(game, 1);
    assert(particle_count(game, e) >= 58, "got %", particle_count(game, e));
} @test

prewarm_starts_full :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.rate = 30;
    emitter.duration = 2;
    emitter.lifetime_min = 1;
    emitter.lifetime_max = 1;
    emitter.prewarm = true;
    e := spawn_with(*game.world, Transform.{}, emitter);

    tick(game, 1.0 / 60);
    assert(particle_count(game, e) >= 28, "a second of particles at once, got %", particle_count(game, e));

    cold := particles_quiet();
    cold.rate = 30;
    cold_entity := spawn_with(*game.world, Transform.{}, cold);

    tick(game, 1.0 / 60);
    assert(particle_count(game, cold_entity) <= 1);
} @test

gravity_pulls_particles_down :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.bursts[0] = .{ time = 0, count = 5 };
    emitter.gravity_scale = 1;
    emitter.space = .WORLD;
    still := particles_quiet();
    still.bursts[0] = .{ time = 0, count = 5 };
    still.space = .WORLD;
    falling := spawn_with(*game.world, Transform.{}, emitter);
    floating := spawn_with(*game.world, Transform.{}, still);

    particles_run(game, 0.5);
    pool := particle_pool(game, falling);

    // y = -g t² / 2 at half a second.
    assert(pool.count == 5);
    assert(pool.py[0] < -1.1 && pool.py[0] > -1.4, "got %", pool.py[0]);
    assert(particle_pool(game, floating).py[0] == 0);
} @test

drag_slows_particles :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    free_flight := particles_quiet();
    free_flight.shape = .CONE;
    free_flight.shape_radius = 0;
    free_flight.shape_angle = 0;
    free_flight.speed_min = 10;
    free_flight.speed_max = 10;
    free_flight.bursts[0] = .{ time = 0, count = 1 };
    dragged := free_flight;
    dragged.drag = 3;
    a := spawn_with(*game.world, Transform.{}, free_flight);
    b := spawn_with(*game.world, Transform.{}, dragged);

    particles_run(game, 0.5);
    assert(particle_pool(game, a).py[0] > 4.7);
    assert(particle_pool(game, b).py[0] < 3.5);
} @test

the_plane_stops_falling_particles :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.lifetime_min = 20;
    emitter.lifetime_max = 20;
    emitter.bursts[0] = .{ time = 0, count = 8 };
    emitter.space = .WORLD;
    emitter.gravity_scale = 1;
    emitter.collide = true;
    emitter.collision_plane_y = 0;
    emitter.bounce = 0;
    e := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 2, 0 } }, emitter);

    lowest: float = 100;

    for 1..180 {
        tick(game, 1.0 / 60);
        pool := particle_pool(game, e);
        for 0..pool.count - 1 lowest = min(lowest, pool.py[it]);
    }

    assert(lowest >= -0.0001, "nothing goes through the plane, lowest %", lowest);
    assert(particle_pool(game, e).py[0] < 0.01, "they rest on it");
    assert(particle_stats(game).collisions >= 8);
} @test

bouncing_keeps_some_energy_and_loses_life :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.lifetime_min = 10;
    emitter.lifetime_max = 10;
    emitter.bursts[0] = .{ time = 0, count = 1 };
    emitter.space = .WORLD;
    emitter.gravity_scale = 1;
    emitter.collide = true;
    emitter.bounce = 0.8;
    emitter.lifetime_loss = 0.3;
    e := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 1, 0 } }, emitter);

    rebounded := false;

    for 1..120 {
        tick(game, 1.0 / 60);
        pool := particle_pool(game, e);
        if pool.count && pool.vy[0] > 1 rebounded = true;
    }

    assert(rebounded, "it came back up");
    assert(particle_count(game, e) == 0, "each hit costs a third of its life, so it died");
} @test

local_particles_follow_the_emitter :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.lifetime_min = 100;
    emitter.lifetime_max = 100;
    emitter.bursts[0] = .{ time = 0, count = 1 };
    local := emitter;
    world_space := emitter;
    world_space.space = .WORLD;
    a := spawn_with(*game.world, Transform.{}, local);
    b := spawn_with(*game.world, Transform.{}, world_space);

    particles_run(game, 0.1);
    transform(game, a).position = Vec3.{ 5, 0, 0 };
    transform(game, b).position = Vec3.{ 5, 0, 0 };
    particles_run(game, 0.1);

    // The world-space particle stayed where it was born; the local one is drawn with the emitter.
    assert(particle_pool(game, a).px[0] == 0 && particle_pool(game, b).px[0] == 0);
    assert(particle_pool(game, a).position.x == 5);
} @test

velocity_and_noise_move_particles :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    drifting := particles_quiet();
    drifting.lifetime_min = 100;
    drifting.lifetime_max = 100;
    drifting.bursts[0] = .{ time = 0, count = 1 };
    drifting.velocity_over_lifetime = Vec3.{ 2, 0, 0 };
    turbulent := drifting;
    turbulent.velocity_over_lifetime = .{};
    turbulent.noise_strength = 10;
    a := spawn_with(*game.world, Transform.{}, drifting);
    b := spawn_with(*game.world, Transform.{}, turbulent);

    particles_run(game, 1);
    assert(abs(particle_pool(game, a).px[0] - 2) < 0.05);
    pool := particle_pool(game, b);

    assert(abs(pool.px[0]) + abs(pool.py[0]) + abs(pool.pz[0]) > 0.01);
} @test

shapes_start_particles_where_they_belong :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    base := particles_quiet();
    base.lifetime_min = 100;
    base.lifetime_max = 100;
    base.bursts[0] = .{ time = 0, count = 200 };
    base.shape_radius = 2;
    base.shape_size = Vec3.{ 4, 2, 6 };

    entities: [6] Entity;

    for shape, i: Particle_Shape.[.POINT, .SPHERE, .HEMISPHERE, .CONE, .BOX, .CIRCLE_EDGE] {
        emitter := base;
        emitter.shape = shape;
        emitter.shape_angle = 30;
        emitter.speed_min = 1;
        emitter.speed_max = 1;
        entities[i] = spawn_with(*game.world, Transform.{}, emitter);
    }

    tick(game, 0.001);

    for 0..199 {
        point := particle_pool(game, entities[0]);

        assert(abs(point.px[it]) < 0.01 && abs(point.py[it]) < 0.01);

        sphere := particle_pool(game, entities[1]);

        assert(length(Vec3.{ sphere.px[it], sphere.py[it], sphere.pz[it] }) <= 2.01);

        hemisphere := particle_pool(game, entities[2]);

        assert(hemisphere.py[it] >= -0.001);

        cone := particle_pool(game, entities[3]);

        assert(cone.py[it] < 0.01 && length(Vec3.{ cone.px[it], 0, cone.pz[it] }) <= 2.01);
        assert(cone.vy[it] >= cos(radians(30.0)) - 0.01, "inside the cone, got %", cone.vy[it]);

        box := particle_pool(game, entities[4]);

        assert(abs(box.px[it]) <= 2.01 && abs(box.py[it]) <= 1.01 && abs(box.pz[it]) <= 3.01);

        circle := particle_pool(game, entities[5]);

        assert(abs(length(Vec3.{ circle.px[it], 0, circle.pz[it] }) - 2) < 0.01 && abs(circle.py[it]) < 0.01);
    }
} @test

curves_gradients_and_noise :: (t: *Test) {
    curve := Particle_Curve.{ 3, .[0, 0.5, 1, 0, 0], .[0, 2, 1, 0, 0] };

    assert(evaluate_curve(curve, 0.25, 9) == 1);
    assert(evaluate_curve(curve, 0.75, 9) == 1.5);
    assert(evaluate_curve(curve, 2, 9) == 1);
    assert(evaluate_curve(.{}, 0.3, 9) == 9);

    gradient := Particle_Gradient.{ 2, .[0, 1, 0, 0, 0], .[.{ 1, 0, 0, 1 }, .{ 0, 0, 1, 1 }, .{}, .{}, .{}] };
    middle := evaluate_gradient(gradient, 0.5);

    assert(middle.r == 0.5 && middle.b == 0.5);

    for 0..50 {
        p := Vec3.{ it * 0.37, it * 0.11, -it * 0.23 };
        n := value_noise(p);
        assert(n >= -1 && n <= 1);
        assert(n == value_noise(p));
    }

    assert(value_noise(Vec3.{ 1, 2, 3 }) == value_noise(Vec3.{ 1, 2, 3 }));
    assert(value_noise(Vec3.{ 0.5, 0.5, 0.5 }) != value_noise(Vec3.{ 7.5, 0.5, 0.5 }));
} @test

// A busy scene: three emitters with different shapes and forces.
particles_build_effects :: (game: *Game, seed: u32) -> [3] Entity {
    fire := particle_preset(.FIRE);
    fire.seed = seed;
    sparks := particle_preset(.SPARKS);
    sparks.seed = seed + 1;
    smoke := particle_preset(.SMOKE);
    smoke.seed = seed + 2;

    result: [3] Entity;
    result[0] = spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 0, 0 } }, fire);
    result[1] = spawn_with(*game.world, Transform.{ position = Vec3.{ 3, 1, 0 } }, sparks);
    result[2] = spawn_with(*game.world, Transform.{ position = Vec3.{ -3, 0, 1 } }, smoke);

    return result;
}

the_same_seed_gives_the_same_particles :: (t: *Test) {
    hashes: [3] u64;

    for variant: 0..2 {
        game := particles_game();

        particles_build_effects(game, ifx variant == 2 then 9 else 5);
        particles_run(game, 2);
        hashes[variant] = particle_hash(game);
        destroy_game(game);
    }

    assert(hashes[0] == hashes[1], "same seed, same hash");
    assert(hashes[0] != hashes[2], "another seed, another hash");
} @test

jobs_do_not_change_the_result :: (t: *Test) {
    hashes: [2] u64;
    jobs: s64;

    for variant: 0..1 {
        game := particles_game(ifx variant == 0 then 0 else 3);

        for 0..9 {
            emitter := particle_preset(.SPARKS);
            emitter.seed = cast(u32) it + 1;
            spawn_with(*game.world, Transform.{ position = Vec3.{ cast(float) it, 0, 0 } }, emitter);
        }

        particles_run(game, 2);
        hashes[variant] = particle_hash(game);
        jobs = particle_stats(game).jobs;
        destroy_game(game);
    }

    assert(hashes[0] == hashes[1], "threads must not matter");
    assert(jobs == 10 * 120, "every emitter is a job each frame, got %", jobs);
} @test

pausing_and_time_scale_follow_the_game :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.rate = 60;
    emitter.lifetime_min = 100;
    emitter.lifetime_max = 100;
    e := spawn_with(*game.world, Transform.{}, emitter);

    particles_run(game, 0.5);
    before := particle_count(game, e);

    game.state = .PAUSED;
    particles_run(game, 0.5);
    assert(particle_count(game, e) == before, "paused");

    game.state = .PLAYING;
    game.time.scale = 0.5;
    particles_run(game, 1);
    gained := particle_count(game, e) - before;

    assert(gained >= 29 && gained <= 31, "half speed, got %", gained);
} @test

sub_emitters_burst_where_particles_die :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);

    // Sparks that burst into embers when they die.
    embers := particles_quiet();
    embers.space = .WORLD;
    embers.lifetime_min = 100;
    embers.lifetime_max = 100;
    ember_entity := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 50, 0 } }, embers);

    parent := particles_quiet();
    parent.space = .WORLD;
    parent.lifetime_min = 0.2;
    parent.lifetime_max = 0.2;
    parent.bursts[0] = .{ time = 0, count = 4 };
    parent.sub_emitter = ember_entity;
    parent.sub_count = 5;
    spawn_with(*game.world, Transform.{ position = Vec3.{ 7, 0, 0 } }, parent);

    particles_run(game, 0.5);
    pool := particle_pool(game, ember_entity);

    assert(pool.count == 20, "four deaths of five, got %", pool.count);
    assert(abs(pool.px[0] - 7) < 0.01 && abs(pool.py[0]) < 0.01, "at the dead particles, got %, %", pool.px[0], pool.py[0]);
    assert(particle_stats(game).sub_spawned == 20);
} @test

pools_follow_their_entities :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particles_quiet();
    emitter.rate = 20;
    a := spawn_with(*game.world, Transform.{}, emitter);
    b := spawn_with(*game.world, Transform.{}, emitter);

    particles_run(game, 0.2);
    assert(particle_stats(game).pools == 2);

    // A copy gets its own pool, not the original's.
    copy := copy_entity(*game.world, a);

    particles_run(game, 0.2);
    assert(particle_stats(game).pools == 3);
    assert(get(*game.world, copy, Particle_Emitter).pool != get(*game.world, a, Particle_Emitter).pool);

    despawn(*game.world, a);
    despawn(*game.world, b);
    particles_run(game, 0.1);
    assert(particle_stats(game).pools == 1);
    assert(particle_count(game, a) == 0);
} @test

emitters_save_and_load :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    emitter := particle_preset(.FOUNTAIN);
    emitter.seed = 77;
    emitter.bursts[1] = .{ time = 1, count = 9, cycles = 2, interval = 0.25 };
    spawn_with(*game.world, Transform.{}, emitter);
    particles_run(game, 0.3);

    text := scene_to_string(*game.world, *game.assets);

    defer Particles_Basic.free(text.data);
    other := particles_game();

    defer destroy_game(other);
    result := load_scene(other, text);

    assert(result.ok && result.warnings == 0, "warnings %", result.warnings);

    loaded := get(*other.world, result.entities[0], Particle_Emitter);

    assert(loaded.seed == 77 && loaded.bursts[1].count == 9 && loaded.bursts[1].cycles == 2);
    assert(loaded.color_over_lifetime.count == 2 && loaded.collide && loaded.space == .WORLD);
    assert(loaded.pool == -1, "runtime state is not saved");
} @test

steady_particles_do_not_allocate :: (t: *Test) {
    game := particles_game();

    defer destroy_game(game);
    push_allocator(as_allocator(*game.memory.heap));
    for 0..3 spawn_particles(game, ifx it % 2 then Particle_Preset.FIRE else .SPARKS, Vec3.{ cast(float) it, 0, 0 });

    particles_run(game, 1);
    tick(game, 1.0 / 60);
    frame := last_frame(*game.profiler);

    assert(frame.counters[Counter.PARTICLES_ALIVE] > 100);
    assert(frame.counters[Counter.PARTICLES_SIMULATED] >= frame.counters[Counter.PARTICLES_ALIVE]);
    assert(frame.counters[Counter.ALLOCATIONS] == 0, "got %", frame.counters[Counter.ALLOCATIONS]);
} @test

// --- Drawing ---

Particles_Fixture :: struct {
    gpu: Gpu_Device;
    game: *Game;
    renderer: *Particles_Engine.Renderer; // the engine's, not the UI's that the editor tests import
    target: Gpu_Texture;
}

PARTICLES_W :: 160;
PARTICLES_H :: 96;

particles_open :: (t: *Test, f: *Particles_Fixture) -> bool {
    if !create_device(*f.gpu) {
        fail(t, "no WebGPU adapter: `--needs gpu` is for runs that have one (Mesa lavapipe on Linux, WARP on Windows, Metal on a Mac)");
        return false;
    }

    settings: Render_Settings;
    settings.shadow_size = 512;
    settings.gi_spacing = 4;
    settings.gi_rays = 32;
    settings.gi_max_probes = 256;
    settings.gi_probes_per_frame = 256;
    settings.sky_top = .{ 0.01, 0.01, 0.015, 1 };
    settings.sky_horizon = .{ 0.01, 0.01, 0.015, 1 };

    begin_error_scope(*f.gpu);
    f.game = create_game(.{ window = false, threads = 0 });
    f.renderer = create_renderer(*f.gpu, .RGBA8Unorm, settings);
    f.target = create_texture(*f.gpu, PARTICLES_W, PARTICLES_H, .RGBA8Unorm, .RenderAttachment | .CopySrc | .TextureBinding);

    return true;
}

particles_close :: (t: *Test, f: *Particles_Fixture) {
    wait_idle(*f.gpu);
    message := check_errors(*f.gpu);
    if message.count fail(t, tprint("WebGPU validation error: %", message));

    release(*f.target);
    destroy_renderer(f.renderer);
    destroy_game(f.game);
    close(*f.gpu);
}

particles_draw :: (f: *Particles_Fixture, frames := 1) {
    for 1..frames {
        tick(f.game, 1.0 / 60);
        render(f.renderer, f.game, f.target);
    }
}

particles_pixel :: (pixels: [] u8, x: s64, y: s64) -> Vec3 {
    i := (y * PARTICLES_W + x) * 4;
    return .{ pixels[i] / 255.0, pixels[i + 1] / 255.0, pixels[i + 2] / 255.0 };
}

// A camera looking at the origin and a puff of glowing particles right there.
particles_glow :: () -> Particle_Emitter {
    e := particles_quiet();
    e.rate = 60;
    e.lifetime_min = 5;
    e.lifetime_max = 5;
    e.shape = .SPHERE;
    e.shape_radius = 0.3;
    e.size_min = 1;
    e.size_max = 1;
    e.color_a = .{ 1, 0.5, 0.1, 1 };
    e.color_b = .{ 1, 0.5, 0.1, 1 };
    e.intensity = 0.1;
    e.color_over_lifetime = .{};

    return e;
}

particles_light_up_their_part_of_the_image :: (t: *Test) {
    f: Particles_Fixture;
    if !particles_open(t, *f) return;

    defer particles_close(t, *f);

    spawn_camera(f.game, .{ 0, 0, 6 }, .{ 0, 0, 0 });
    particles_draw(*f, 2);
    before := read_pixels(f.renderer, f.target);

    defer array_free(before);
    assert(f.renderer.stats.particles == 0 && f.renderer.stats.particle_draws == 0);

    e := spawn_with(*f.game.world, Transform.{}, particles_glow());

    particles_draw(*f, 20);
    after := read_pixels(f.renderer, f.target);

    defer array_free(after);

    // The middle is lit warm; the corners are the sky as before.
    centre := particles_pixel(after, PARTICLES_W / 2, PARTICLES_H / 2);
    old := particles_pixel(before, PARTICLES_W / 2, PARTICLES_H / 2);

    assert(centre.x > old.x + 0.2 && centre.x > centre.z + 0.1, "orange particles_glow expected, got % over %", centre, old);
    assert(particles_pixel(after, 3, 3) == particles_pixel(before, 3, 3), "the corner is untouched");
    assert(particles_pixel(after, PARTICLES_W - 4, PARTICLES_H - 4) == particles_pixel(before, PARTICLES_W - 4, PARTICLES_H - 4));

    sync_stats(f.renderer);
    assert(f.renderer.stats.particles == particle_count(f.game, e), "drawn %, alive %", f.renderer.stats.particles, particle_count(f.game, e));
    assert(f.renderer.stats.particle_draws == 1);
    // The renderer ran after the frame closed, so its counts are in the frame being filled.
    frame := f.game.profiler.current;

    assert(frame.counters[Counter.PARTICLES_DRAWN] == f.renderer.stats.particles);
    assert(frame.counters[Counter.PARTICLE_DRAWS] == 1);
} @test @needs(.GPU)

opaque_surfaces_hide_particles :: (t: *Test) {
    f: Particles_Fixture;
    if !particles_open(t, *f) return;

    defer particles_close(t, *f);

    spawn_camera(f.game, .{ 0, 0, 6 }, .{ 0, 0, 0 });
    spawn_sun(f.game);
    _ := spawn_shape(f.game, .BOX, .{ 0, 0, 2 }, color = .{ 0.9, 0.1, 0.1, 1 }, scale = .{ 6, 6, 0.5 });

    particles_draw(*f, 2);
    plain := read_pixels(f.renderer, f.target);

    defer array_free(plain);

    // Behind the wall: the same picture. In front of it: lit.
    behind := particles_glow();
    behind_entity := spawn_with(*f.game.world, Transform.{ position = Vec3.{ 0, 0, -1 } }, behind);

    particles_draw(*f, 20);
    hidden := read_pixels(f.renderer, f.target);

    defer array_free(hidden);
    assert(length(particles_pixel(hidden, PARTICLES_W / 2, PARTICLES_H / 2) - particles_pixel(plain, PARTICLES_W / 2, PARTICLES_H / 2)) < 0.03, "the wall hides the particles_glow");

    despawn(*f.game.world, behind_entity);
    spawn_with(*f.game.world, Transform.{ position = Vec3.{ 0, 0, 3.5 } }, particles_glow());
    particles_draw(*f, 20);
    shown := read_pixels(f.renderer, f.target);

    defer array_free(shown);
    assert(particles_pixel(shown, PARTICLES_W / 2, PARTICLES_H / 2).y > particles_pixel(plain, PARTICLES_W / 2, PARTICLES_H / 2).y + 0.1, "the particles_glow in front of the wall shows, got % over %", particles_pixel(shown, PARTICLES_W / 2, PARTICLES_H / 2), particles_pixel(plain, PARTICLES_W / 2, PARTICLES_H / 2));
} @test @needs(.GPU)

emitters_with_one_blend_draw_together :: (t: *Test) {
    f: Particles_Fixture;
    if !particles_open(t, *f) return;

    defer particles_close(t, *f);

    spawn_camera(f.game, .{ 0, 0, 6 }, .{ 0, 0, 0 });

    for 0..2 {
        emitter := particles_glow();
        emitter.blend = ifx it == 1 then Particle_Blend.ALPHA else .ADDITIVE;
        emitter.sorting = .BY_DISTANCE;
        spawn_with(*f.game.world, Transform.{ position = Vec3.{ cast(float) it - 1, 0, -cast(float) it } }, emitter);
    }

    particles_draw(*f, 10);

    // Far to near they are additive, alpha, additive: three runs, one particles_draw each.
    assert(f.renderer.stats.particle_draws == 3, "got %", f.renderer.stats.particle_draws);
    assert(f.renderer.stats.particles == particle_stats(f.game).alive);
} @test @needs(.GPU)

every_look_and_mode_is_valid_on_the_gpu :: (t: *Test) {
    f: Particles_Fixture;
    if !particles_open(t, *f) return;

    defer particles_close(t, *f);

    spawn_camera(f.game, .{ 0, 2, 7 }, .{ 0, 1, 0 });
    spawn_sun(f.game);
    spawn_shape(f.game, .PLANE);
    spawn_shape(f.game, .BOX, .{ 0, 0.5, 0 });

    for preset: Particle_Preset.[.FIRE, .SMOKE, .SPARKS, .FOUNTAIN] {
        emitter := particle_preset(preset);
        emitter.soft_distance = 0.5;
        spawn_with(*f.game.world, Transform.{ position = Vec3.{ cast(float) preset * 1.5 - 2, 0.3, 0 } }, emitter);
    }

    for sorting: Particle_Sort.[.OLDEST_FIRST, .YOUNGEST_FIRST, .BY_DISTANCE] {
        emitter := particles_glow();
        emitter.sorting = sorting;
        emitter.soft_distance = 1;
        spawn_with(*f.game.world, Transform.{ position = Vec3.{ 0, 1, 1 } }, emitter);
    }

    particles_draw(*f, 40);
    assert(f.renderer.stats.particles > 100);
    assert(f.renderer.stats.draws > f.renderer.stats.particle_draws);
} @test @needs(.GPU)

soft_particles_fade_where_they_meet_surfaces :: (t: *Test) {
    f: Particles_Fixture;
    if !particles_open(t, *f) return;

    defer particles_close(t, *f);

    spawn_camera(f.game, .{ 0, 0, 6 }, .{ 0, 0, 0 });
    spawn_sun(f.game);
    spawn_shape(f.game, .BOX, .{ 0, 0, -0.1 }, color = .{ 0.1, 0.1, 0.9, 1 }, scale = .{ 8, 8, 0.2 });

    // A particles_glow that sits in the wall: hard edges cut it at the surface, soft ones fade it there.
    emitter := particles_glow();
    emitter.shape_radius = 0.05;
    emitter.size_min = 2;
    emitter.size_max = 2;
    emitter.intensity = 1;
    e := spawn_with(*f.game.world, Transform.{ position = Vec3.{ 0, 0, 0 } }, emitter);

    particles_draw(*f, 30);
    hard := read_pixels(f.renderer, f.target);

    defer array_free(hard);

    get(*f.game.world, e, Particle_Emitter).soft_distance = 3;
    particles_draw(*f, 2);
    soft := read_pixels(f.renderer, f.target);

    defer array_free(soft);

    a := particles_pixel(hard, PARTICLES_W / 2, PARTICLES_H / 2);
    b := particles_pixel(soft, PARTICLES_W / 2, PARTICLES_H / 2);

    assert(a.x > b.x + 0.02, "soft particles are dimmer at the wall: hard %, soft %", a, b);
} @test @needs(.GPU)
