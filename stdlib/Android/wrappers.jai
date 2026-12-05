#if USE_GLUE_NATIVE_PORT {
    // Reads the next lifecycle command the activity queued for `android_app`.
    //
    // Returns -1 when no command could be read. Pass the result to [android_app_pre_exec_cmd] before
    // handling it and to [android_app_post_exec_cmd] afterwards. Reading the save-state command frees the
    // app's previous saved state.
    android_app_read_cmd :: (android_app: *Android_App) -> s8 {
        return Commands.read_command(android_app);
    }

    // Applies the part of `cmd` that must happen before the app handles it.
    //
    // Swaps the input queue on `INPUT_CHANGED`, reloads the configuration on `CONFIG_CHANGED`, and records
    // the new window, activity state or destroy request for the lifecycle commands.
    android_app_pre_exec_cmd :: (android_app: *Android_App, cmd: s8) {
        if cmd == cast(s8) APP_CMD.INPUT_CHANGED {
            Commands.lock(android_app);
            defer Commands.unlock(android_app);
            if android_app.inputQueue AInputQueue_detachLooper(android_app.inputQueue);

            android_app.inputQueue = android_app.pendingInputQueue;
            if android_app.inputQueue {
                AInputQueue_attachLooper(android_app.inputQueue, android_app.looper, cast(s32) LOOPER_ID.INPUT,
                                        null, *android_app.inputPollSource);
            }

            Commands.signal(android_app);
        } else if cmd == cast(s8) APP_CMD.CONFIG_CHANGED {
            AConfiguration_fromAssetManager(android_app.config, android_app.activity.assetManager);
        } else {
            Commands.pre_state(android_app, cmd);
        }

        if cmd == cast(s8) APP_CMD.INIT_WINDOW && android_app.window binding_received_window = true;
    }

    // Applies the part of `cmd` that must happen after the app has handled it.
    //
    // Clears `android_app.window` after `TERM_WINDOW`, marks the state as saved after `SAVE_STATE`, and
    // frees the saved state after `RESUME`.
    android_app_post_exec_cmd :: (android_app: *Android_App, cmd: s8) {
        Commands.post_state(android_app, cmd);
    }
}

#if !USE_GLUE_NATIVE_PORT {
    // Only a borrowed external-runtime app may enter this SDK delegate. The
    // compact public record is a view, never storage allocated for the SDK.
    android_app_pre_exec_cmd :: (android_app: *Android_App, cmd: s8) -> void #c_call {
        binding_sdk_pre_exec_cmd(android_app, cmd);
        if cmd == cast(s8) APP_CMD.INIT_WINDOW && android_app.window binding_received_window = true;
    }
}

#scope_file
Commands :: #import "internal/bindings/android-commands";

#if !USE_GLUE_NATIVE_PORT {
    binding_glue :: #library,system "android_native_app_glue"; @native(external)
    binding_sdk_pre_exec_cmd :: (app: *Android_App, cmd: s8) #foreign binding_glue "android_app_pre_exec_cmd";
}

binding_received_window: bool;
