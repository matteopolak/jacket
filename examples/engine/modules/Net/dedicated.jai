// A dedicated server is a headless game that hosts a `Net`. `run_dedicated_server` is the whole `main` of one.

// Runs a headless server until `game.quit` is set (or `options.frame_limit` frames have run). `setup` runs once, after
// the server is listening, to add systems, register `net_predict` and spawn the world. With `pace` the loop sleeps to
// keep real time at the fixed step; pass `pace = false` in tests to run as fast as possible. A WebSocket server
// (`config.kind == .WEBSOCKET`) runs its loop on an `Io` fiber. As in `run_game`, what a frame allocates in temporary
// storage is gone when the frame ends. Returns false only if the loop never ran; a server that cannot listen asserts in
// `net_host`.
//
// ```jai,no_run
// main :: () {
//     run_dedicated_server(.{ fixed_hz = 60 }, (game: *Game, net: *Net) {
//         net_predict(net, move_player);
//         spawn_with(*game.world, Transform.{});
//     }, .{ port = 7777 });
// }
// ```
run_dedicated_server :: (options: Game_Options, setup: (game: *Game, net: *Net), config := Net_Config.{},
                         pace := true) -> bool {
    headless := options;
    headless.window = false;

    // On the heap: the WebSocket path reaches it through a file-scope pointer.
    server := New(Dedicated_Run);

    defer free(server);

    server.options = headless;
    server.setup = setup;
    server.config = config;
    server.pace = pace;

    if config.kind == .WEBSOCKET && !config.transport {
        // The Io root fiber takes no arguments, so the run is reached through a file-scope pointer.
        dedicated_current = server;
        DedicatedIo.io_run(() {
            dedicated_loop(dedicated_current);
        });
        dedicated_current = null;
    } else {
        dedicated_loop(server);
    }

    return server.ok;
}

#scope_file

DedicatedIo :: #import "Extensions/Io";

// The settings and result of one run.
Dedicated_Run :: struct {
    options: Game_Options;
    setup: (game: *Game, net: *Net);
    config: Net_Config;
    pace: bool;
    ok: bool;
}

// The run the WebSocket loop serves; set only while it runs.
dedicated_current: *Dedicated_Run;

// Creates the game and the server, runs `setup`, then ticks until the game quits.
dedicated_loop :: (run: *Dedicated_Run) {
    game := create_game(run.options);

    defer destroy_game(game);

    net := net_host(game, run.config);

    defer net_close(net);

    run.setup(game, net);

    dt := 1.0 / cast(float64) max(run.options.fixed_hz, 1);
    next := monotonic_seconds();
    before_frames := get_temporary_storage_mark();

    while !game.quit {
        tick(game, cast(float) dt);
        set_temporary_storage_mark(before_frames);
        if run.options.frame_limit > 0 && game.time.frame >= run.options.frame_limit break;

        if !run.pace continue;

        next += dt;
        wait := next - monotonic_seconds();

        if wait > 0.0005 {
            milliseconds := cast(s64) (wait * 1000);
            if DedicatedIo.in_scheduler() DedicatedIo.sleep(milliseconds);
            else sleep_milliseconds(cast(s32) milliseconds);
        } else if DedicatedIo.in_scheduler() {
            DedicatedIo.yield();
        }

        // After a long stall do not try to catch up with a burst of frames.
        if wait < -0.25 next = monotonic_seconds();
    }

    run.ok = true;
}

// The monotonic clock in seconds. It never gives an invalid time, so the flag is not needed.
monotonic_seconds :: () -> float64 {
    seconds, _ := to_float64_seconds(current_time_monotonic());
    return seconds;
}
