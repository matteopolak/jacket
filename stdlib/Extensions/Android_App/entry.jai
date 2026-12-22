// The entry point of the app: the system loads the library, calls `ANativeActivity_onCreate` on its main thread, and
// this file starts a thread that runs `MAIN`, so the app never blocks the system's thread.
//
// What the thread knows lives in `native_app`: the activity, the current window (null until the system makes one and
// again after it takes it away), the activity's state and whether it is being destroyed. The window and state change
// under a lock; the procedures of this module read them. When `MAIN` returns the activity is finished.
//
// The system can destroy the activity and make a new one in the same process, for example when the font scale or the
// dark mode changes. The new activity starts a new thread that runs `MAIN` again. The program's globals keep what the
// last run left in them.

#scope_file

// The temporary storage of the app's thread.
app_temporary_memory: [1048576] u8;

// The state the system's callbacks leave for the app's thread. There is one activity at a time in the process.
native_app: Android.Android_App;

// The window the app's thread was last given.
held_window: *Android.ANativeWindow;

#scope_module

// Holds a reference to `window`, which the app's thread is about to be given, and drops the one held before. The
// system can take a window away while the thread still uses it; the reference keeps the pointer valid, so those
// calls fail instead of reading freed memory. Called under the state's lock, or once the thread has ended.
hold_window :: (window: *Android.ANativeWindow) #c_call {
    if window == held_window return;

    if held_window Android.ANativeWindow_release(held_window);

    if window Android.ANativeWindow_acquire(window);

    held_window = window;
}

// The state the activity's callbacks keep for the app's thread, read under its lock.
app_state :: () -> *Android.Android_App {
    return *native_app;
}

#scope_file

#program_export "ANativeActivity_onCreate"
activity_created :: (activity: *Android.ANativeActivity, saved_state: *void, saved_state_size: u64) #c_call {
    // The last activity's thread was joined when it was destroyed. Nothing it left holds for this one.
    native_app = .{};
    app := *native_app;

    app.activity = activity;
    App_Files.set_app_files_directory(activity.internalDataPath);
    app.savedState = saved_state;
    app.savedStateSize = saved_state_size;
    pthread_mutex_init(*app.mutex, null);
    pthread_cond_init(*app.cond, null);

    callbacks := activity.callbacks;

    callbacks.onStart = activity_started;
    callbacks.onResume = activity_resumed;
    callbacks.onPause = activity_paused;
    callbacks.onStop = activity_stopped;
    callbacks.onDestroy = activity_destroyed;
    callbacks.onNativeWindowCreated = window_created;
    callbacks.onNativeWindowDestroyed = window_destroyed;
    activity.instance = app;

    started := pthread_create(*app.thread, null, app_thread, app);

    if started != 0 {
        app.running = 0;
        return;
    }

    // Nothing the activity does is handled before the thread is up.
    pthread_mutex_lock(*app.mutex);
    while app.running == 0 pthread_cond_wait(*app.cond, *app.mutex);

    pthread_mutex_unlock(*app.mutex);
}

set_state :: (app: *Android.Android_App, state: Android.APP_CMD) #c_call {
    pthread_mutex_lock(*app.mutex);
    app.activityState = cast(s32) state;
    pthread_cond_broadcast(*app.cond);
    pthread_mutex_unlock(*app.mutex);
}

activity_started :: (activity: *Android.ANativeActivity) #c_call {
    set_state(cast(*Android.Android_App) activity.instance, .START);
}

activity_resumed :: (activity: *Android.ANativeActivity) #c_call {
    set_state(cast(*Android.Android_App) activity.instance, .RESUME);
}

activity_paused :: (activity: *Android.ANativeActivity) #c_call {
    set_state(cast(*Android.Android_App) activity.instance, .PAUSE);
}

activity_stopped :: (activity: *Android.ANativeActivity) #c_call {
    set_state(cast(*Android.Android_App) activity.instance, .STOP);
}

activity_destroyed :: (activity: *Android.ANativeActivity) #c_call {
    app := cast(*Android.Android_App) activity.instance;

    pthread_mutex_lock(*app.mutex);
    app.destroyRequested = 1;
    pthread_cond_broadcast(*app.cond);
    pthread_mutex_unlock(*app.mutex);
    pthread_join(app.thread, null);

    hold_window(null);
}

window_created :: (activity: *Android.ANativeActivity, window: *Android.ANativeWindow) #c_call {
    app := cast(*Android.Android_App) activity.instance;

    pthread_mutex_lock(*app.mutex);
    app.window = window;
    pthread_cond_broadcast(*app.cond);
    pthread_mutex_unlock(*app.mutex);
}

// The thread may still be using the window: the reference `hold_window` took keeps it valid.
window_destroyed :: (activity: *Android.ANativeActivity, window: *Android.ANativeWindow) #c_call {
    app := cast(*Android.Android_App) activity.instance;

    pthread_mutex_lock(*app.mutex);
    app.window = null;
    pthread_cond_broadcast(*app.cond);
    pthread_mutex_unlock(*app.mutex);
}

app_thread :: (data: *void) -> *void #c_call {
    app := cast(*Android.Android_App) data;
    storage: Temporary_Storage;
    ctx: #Context;

    set_initial_data(*storage, app_temporary_memory.count, app_temporary_memory.data);
    ctx.temporary_storage = *storage;

    pthread_mutex_lock(*app.mutex);
    app.running = 1;
    pthread_cond_broadcast(*app.cond);
    pthread_mutex_unlock(*app.mutex);

    if WAIT_FOR_FOREGROUND {
        pthread_mutex_lock(*app.mutex);
        while app.activityState != cast(s32) Android.APP_CMD.RESUME && app.destroyRequested == 0 pthread_cond_wait(*app.cond, *app.mutex);
        pthread_mutex_unlock(*app.mutex);
    }

    if app.destroyRequested == 0 {
        push_context ctx {
            MAIN();
        }

        // The app's procedure returned: end the activity, and wait for the system to say it is gone.
        Android.ANativeActivity_finish(app.activity);

        pthread_mutex_lock(*app.mutex);
        while app.destroyRequested == 0 pthread_cond_wait(*app.cond, *app.mutex);

        pthread_mutex_unlock(*app.mutex);
    }

    return null;
}
