// The game: a world, its assets, input, time and the systems that run every frame.
//
// A frame runs the systems by stage: PRE_UPDATE once, FIXED_UPDATE zero or more times at a fixed
// rate (gameplay and physics, which must be deterministic), UPDATE once with the frame's delta
// time, then the scene graph, POST_UPDATE and RENDER. Each stage's systems run in the order they
// were added, after `order`. The editor drives the same `tick` and decides whether the simulation
// stages run (playing), wait (paused) or advance one fixed step (step).

// When a system runs in a frame.
Stage :: enum u8 {
    STARTUP; // once, before the first frame
    PRE_UPDATE; // input and network receive
    FIXED_UPDATE; // gameplay and physics, at `time.fixed_dt`
    UPDATE; // once per frame with the frame's dt
    POST_UPDATE; // after the scene graph: cameras, audio, network send
    RENDER;
    SHUTDOWN;
}

// A procedure the game runs every frame (or every fixed step).
System_Proc :: #type (game: *Game);

// A registered system.
System :: struct {
    name: string;
    stage: Stage;
    proc: System_Proc;
    order: s32;
    enabled := true;
    edit_mode: bool; // also runs while the editor is not playing
    library: s32; // the hot-reloaded library that added it (hot.jai); 0 for the program itself
}

// Whether the simulation runs.
Play_State :: enum u8 {
    PLAYING;
    PAUSED;
    EDITING; // the editor's scene view: nothing simulates
}

// Clocks of a game. `dt` is the frame's time, `fixed_dt` the simulation step; `alpha` says how far
// the frame is between the last two fixed steps, for smoothing what is drawn.
Game_Time :: struct {
    fixed_dt: float = 1.0 / 60; @range(0.001,0.1)
    max_steps_per_frame: s32 = 8; @range(1,32)
    scale: float = 1; @range(0,4)
    dt: float;
    time: float64; // simulated seconds
    real_time: float64;
    frame: s64;
    tick: s64; // fixed steps taken
    accumulator: float64;
    alpha: float;
}

// What to make a game with. Every field has a default, so `.{}` works.
Game_Options :: struct {
    title := "Jacket Engine";
    width: s32 = 1280;
    height: s32 = 720;
    fixed_hz: s32 = 60;
    threads: s64 = -1; // workers; -1: one per core but one
    seed: u64 = 1;
    vsync := true; // wait for the display before showing a frame; change it later with `set_vsync`
    max_fps: s32; // frames a second at most (0: no limit beyond vsync); may change while running
    background_fps: s32 = 10; // while the window is minimised or another app has focus (0: as in front)
    window := true; // false: no window and no GPU (dedicated servers, tests)
    frame_limit: s64; // stop after this many frames (0: until closed)
    frame_dt: float; // a fixed frame time for headless runs (0: the fixed step)
    asset_root := ".";
}

// Everything a running game has.
Game :: struct {
    options: Game_Options;
    world: World;
    assets: Assets;
    fonts: Game_Fonts; // the fonts `Text` is drawn with
    input: Input_State;
    time: Game_Time;
    jobs: Jobs;
    memory: Engine_Memory;
    profiler: Profiler;
    debug: Debug_Draw;
    rng: Prng;
    systems: [..] System;
    state: Play_State;
    step_requested: bool;
    quit: bool;
    started: bool;
    view_size: Vec2 = .{ 1280, 720 }; // pixels the game renders into
    user_data: *void;

    // Optional services, set up by the plugins that provide them.
    services: [..] Service;
}

// A subsystem attached to the game (physics, renderer, audio, network). `close` runs at shutdown,
// in reverse order of attachment. `abort` runs instead of `close` when the library that added the service is refused
// (its load failed): the service puts back what the library changed.
Service :: struct {
    name: string;
    data: *void;
    close: (game: *Game, data: *void);
    abort: (game: *Game, data: *void);
    library: s32; // the hot-reloaded library that added it (hot.jai); 0 for the program itself
}

// Makes a game with its default systems, but no window: call `run_game` for a window, or drive it
// with `tick` (the editor and tests do).
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// e := spawn_with(*game.world, Transform.{}, Spin.{ speed = 1 });
// for 1..10 tick(game, 1.0 / 60);
// assert(game.time.tick == 10);
// ```
create_game :: (options := Game_Options.{}) -> *Game {
    game := New(Game);
    game.options = options;
    game.time.fixed_dt = 1.0 / max(options.fixed_hz, 1);
    game.rng.state = ifx options.seed then options.seed else 1;
    game.view_size = .{ cast(float) options.width, cast(float) options.height };
    game.assets.root = options.asset_root;
    game.fonts.root = options.asset_root;

    init(*game.memory);
    start(*game.jobs, options.threads);

    add_system(game, "behaviours", .UPDATE, run_behaviours);
    add_system(game, "spin", .UPDATE, run_spin);
    add_system(game, "particles", .UPDATE, run_particles, edit_mode = true);
    add_system(game, "prefabs", .PRE_UPDATE, run_prefabs, edit_mode = true);

    return game;
}

// Shuts the game's services down and releases everything.
destroy_game :: (game: *Game) {
    run_stage(game, .SHUTDOWN);

    for < game.services if it.close it.close(game, it.data);

    array_free(game.services);

    close(*game.jobs);
    free(*game.world);
    free(*game.assets);
    free(*game.fonts);
    free(*game.input);
    free(*game.debug);
    free(*game.profiler);
    fini(*game.memory);
    array_free(game.systems);

    if active_profiler == *game.profiler active_profiler = null;

    Basic.free(game);
}

// Adds a system. Systems of one stage run in `order`, then in the order they were added.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// add_system(game, "count", .FIXED_UPDATE, (g: *Game) {
//     g.user_data = cast(*void) (cast(s64) g.user_data + 1);
// });
// tick(game, 0.05);
// assert(cast(s64) game.user_data == 3);
// ```
add_system :: (game: *Game, name: string, stage: Stage, proc: System_Proc, order: s32 = 0, edit_mode := false) {
    system := System.{ name = name, stage = stage, proc = proc, order = order, edit_mode = edit_mode, library = hot_generation };

    // Keep the list sorted by stage, then order, inserting after equals so addition order holds.
    index := game.systems.count;

    for game.systems {
        if it.stage > stage || (it.stage == stage && it.order > order) {
            index = it_index;
            break;
        }
    }

    array_insert_at(*game.systems, system, index);
}

// Turns a system on or off by name. Returns false if there is no such system.
enable_system :: (game: *Game, name: string, enabled: bool) -> bool {
    for *game.systems if it.name == name {
        it.enabled = enabled;
        return true;
    }

    return false;
}

// Attaches a service; its `close` runs when the game is destroyed. A library's service may have an `abort`, which runs
// instead when the library is refused.
add_service :: (game: *Game, name: string, data: *void, close: (game: *Game, data: *void) = null, abort: (game: *Game, data: *void) = null) {
    array_add(*game.services, .{ name, data, close, abort, hot_generation });
}

// The data of the service with this name, or null.
find_service :: (game: *Game, name: string) -> *void {
    for game.services if it.name == name return it.data;
    return null;
}

// Runs one frame of `real_dt` seconds: input stages, fixed steps, update, scene graph, render.
tick :: (game: *Game, real_dt: float) {
    active_profiler = *game.profiler;
    reset_counters(*game.memory.heap);
    begin_frame(*game.profiler);
    profile_zone("frame");

    if !game.started {
        game.started = true;
        run_stage(game, .STARTUP);
        flush(*game.world);
    }

    simulating := game.state == .PLAYING || game.step_requested;
    time := *game.time;
    time.real_time += real_dt;
    time.frame += 1;
    time.dt = ifx game.state == .PLAYING then real_dt * time.scale else 0;

    run_stage(game, .PRE_UPDATE);

    if game.state == .PLAYING {
        time.accumulator += time.dt;
        steps := 0;

        while time.accumulator >= time.fixed_dt && steps < time.max_steps_per_frame {
            fixed_step(game);
            time.accumulator -= time.fixed_dt;
            steps += 1;
        }

        // Too far behind: drop the backlog rather than spiral.
        if steps == time.max_steps_per_frame time.accumulator = 0;
    } else if game.step_requested {
        fixed_step(game);
        time.dt = time.fixed_dt;
    }

    time.alpha = cast(float) (time.accumulator / time.fixed_dt);

    if simulating run_stage(game, .UPDATE);
    else run_stage(game, .UPDATE, edit_only = true);

    game.step_requested = false;
    flush(*game.world);

    {
        profile_zone("scene graph");
        update_world_matrices(*game.world);
    }

    run_stage(game, .POST_UPDATE, edit_only = !simulating);
    flush(*game.world);
    run_stage(game, .RENDER, edit_only = false);

    end_frame(*game.input);
    clear(*game.debug);
    next_frame(*game.memory);

    used, _ := frame_usage(*game.memory);

    set_counter(.ALLOCATIONS, game.memory.heap.counters.allocations);
    set_counter(.ALLOCATED_BYTES, game.memory.heap.counters.bytes_allocated);
    set_counter(.FRAME_ARENA_BYTES, used);
    set_counter(.JOB_BATCHES, game.jobs.stats.batches);

    end_frame(*game.profiler);
}

// Asks for one fixed step while paused (the editor's step button).
step_once :: (game: *Game) {
    game.step_requested = true;
}

// Runs a game in a window (or headless with `window = false`) until it quits. `setup` runs once to
// add systems and spawn the scene. Returns false, with the reason logged, when the window or its
// graphics device cannot be opened.
//
// What a frame allocates in temporary storage is gone when the frame ends; what `setup` and the code
// before `run_game` put there stays.
//
// ```jai,no_run
// main :: () {
//     if !run_game(.{ title = "Hello" }, (game: *Game) {
//         spawn_camera(game, .{ 0, 2, 6 });
//         spawn_sun(game);
//         spawn_shape(game, .BOX, .{ 0, 0.5, 0 });
//     }) exit(1);
// }
// ```
run_game :: (options: Game_Options, setup: (game: *Game)) -> bool #must {
    game := create_game(options);

    defer destroy_game(game);

    // Count heap traffic from here on: the profiler's allocations per frame.
    push_allocator(as_allocator(*game.memory.heap));

    register_builtin_components();

    if options.window {
        if !open_platform(game) return false;
        enable_audio(game);
        enable_hot_reload(game);
        #if OS == .LINUX attach_gamepad(game);
    }

    setup(game);

    before_frames := get_temporary_storage_mark();

    while !game.quit {
        dt := platform_frame(game);

        if game.quit break;

        tick(game, dt);
        set_temporary_storage_mark(before_frames);

        if options.frame_limit > 0 && game.time.frame >= options.frame_limit break;

        wait_for_next_frame(game);
    }

    return true;
}

// Seconds a frame should take at least, from the game's options: `max_fps` in front, and
// `background_fps` while the window is out of focus or not `visible` (minimised). Zero means no
// wait beyond vsync. A hidden window never presents, so it waits even when no rate is set.
frame_budget :: (options: Game_Options, focused: bool, visible: bool) -> float {
    rate := options.max_fps;

    if (!focused || !visible) && options.background_fps > 0 {
        rate = ifx rate > 0 then min(rate, options.background_fps) else options.background_fps;
    }

    if rate > 0 return 1.0 / rate;
    if !visible return 1.0 / HIDDEN_FPS;

    return 0;
}

// The entity's transform, for convenience.
transform :: (game: *Game, e: Entity) -> *Transform {
    return get(*game.world, e, Transform);
}

// Logs a line to the console (the editor shows it).
log :: (format: string, args: ..Any, level := Log_Level.INFO) {
    message := tprint(format, ..args);
    add_log_entry(level, message);
}

// How important a log line is.
Log_Level :: enum u8 {
    TRACE;
    INFO;
    WARNING;
    ERROR;
}

// One line of the log.
Log_Entry :: struct {
    level: Log_Level;
    frame: s64;
    text: string;
}

// The last lines logged, oldest first (a ring).
log_entries: [..] Log_Entry;

// How many lines the log keeps.
LOG_CAPACITY :: 2000;

// Adds a line to the log and prints it.
add_log_entry :: (level: Log_Level, text: string) {
    if hot_link {
        hot_link.log(hot_link, level, text);
        return;
    }

    copy := copy_string(text,, context.default_allocator);
    frame := ifx active_profiler then active_profiler.frame_index else 0;

    if !log_entries.allocator.proc log_entries.allocator = context.default_allocator;

    if log_entries.count >= LOG_CAPACITY {
        Basic.free(log_entries[0].text.data,, context.default_allocator);
        array_ordered_remove_by_index(*log_entries, 0);
    }

    array_add(*log_entries, .{ level, frame, copy });
    print("%\n", text);
}

#scope_module

fixed_step :: (game: *Game) {
    profile_zone("fixed step");
    run_stage(game, .FIXED_UPDATE);
    flush(*game.world);
    game.time.tick += 1;
    game.time.time += game.time.fixed_dt;
}

run_stage :: (game: *Game, stage: Stage, edit_only := false) {
    for game.systems {
        if it.stage != stage || !it.enabled continue;
        if edit_only && !it.edit_mode continue;

        zone := begin_zone(it.name);

        it.proc(game);
        end_zone(zone);
    }
}

run_behaviours :: (game: *Game) {
    dt := game.time.dt;

    for view: query(*game.world, .[Behaviour]) {
        behaviours := column(view, Behaviour);
        list := entities(view);

        for behaviours if it.update it.update(game, list[it_index], dt);
    }
}

run_spin :: (game: *Game) {
    dt := game.time.dt;

    for view: query(*game.world, .[Spin, Transform]) {
        spins := column(view, Spin);
        transforms := column(view, Transform);

        for *transforms {
            s := spins[it_index];
            it.rotation = normalize_or(quat_axis_angle(normalize_or_zero(s.axis), s.speed * dt) * it.rotation, Quat.IDENTITY);
        }

        count(.ENTITIES_UPDATED, view.count);
    }
}

#scope_file

Basic :: #import "Basic";

#scope_file

// How often a hidden window with no background rate still runs the game.
HIDDEN_FPS :: 30;
