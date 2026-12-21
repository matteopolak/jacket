// Connects to the memory viewer. Does nothing unless `MEMORY_DEBUGGER` and
// `VISUALIZE_MEMORY_DEBUGGER` are both on, and logs once when the target has no way to connect or
// the connection fails for a reason other than there being no viewer yet. Compile-time code never
// connects: the viewer shows the program, not the compiler running it.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:33:16], [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:03:30]
vis_init :: () {
    #if VISUALIZATION_ENABLED {
        if #compile_time return;
        if !visualization_try_lock() return;

        defer visualization_finish();
        valid, now := visualization_clock();
        if valid visualization_connect_locked(now);
        else visualization_fail_once("Memory visualization transport/clock is unavailable on this target");
    }
}

// Sends `s` to the memory viewer's table of names, if it is not there yet.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:33:19]
maybe_add_string :: (s: string) {
    #if VISUALIZATION_ENABLED {
        while !visualization_try_lock() {}
        defer visualization_finish();
        visualization_intern_string(s);
    }
}

// Sends the memory viewer a snapshot of live allocations now.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:33:16]
vis_update :: () {
    #if VISUALIZATION_ENABLED {
        if #compile_time return;
        if !visualization_try_lock() return;

        defer visualization_finish();
        valid, now := visualization_clock();
        if !valid {
            visualization_fail_once("Memory visualization transport/clock is unavailable on this target");
            return;
        }

        if !visualization_connect_locked(now) return;

        visualization_last_update = now;
        visualization_has_update = true;
        visualization_send_snapshot_locked();
    }
}

// Sends the memory viewer a snapshot when the update interval has passed since the last one.
// Allocator calls do this; once [memory_visualizer_per_frame_update] has been called they stop.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:33:27]
vis_update_if_it_has_been_long_enough :: () {
    #if VISUALIZATION_ENABLED {
        if #compile_time || atomic_load(*visualization_explicit_frames) != 0 || !visualization_try_lock() return;

        defer visualization_finish();
        valid, now := visualization_clock();
        if !valid {
            visualization_fail_once("Memory visualization transport/clock is unavailable on this target");
            return;
        }

        if !visualization_connect_locked(now) return;
        if visualization_has_update && now - visualization_last_update < UPDATE_INTERVAL return;

        visualization_last_update = now;
        visualization_has_update = true;
        visualization_send_snapshot_locked();
    }
}

#scope_module
UPDATE_INTERVAL :: 250_000_000;
VISUALIZATION_NATIVE :: OS == .MACOS || OS == .IOS || OS == .LINUX || OS == .WINDOWS;
VISUALIZATION_ENABLED :: MEMORY_DEBUGGER && VISUALIZE_MEMORY_DEBUGGER && REPLACEMENT_INTERFACE == Own_Debugger_Interface;
