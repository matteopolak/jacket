// The entry point of an app that is one native activity, for a program that gives
// `DEFINE_ANDROID_MAIN_AND_CALL_THIS` a procedure: the system loads the library, calls
// `ANativeActivity_onCreate` on the app's main thread, and this file starts a thread that runs the
// procedure, so the app never blocks the system's thread.
//
// What the thread knows lives in [native_app]: the activity, the current window (null until the
// system makes one and again after it takes it away), the activity's state and whether it is
// being destroyed. The window and state change under a lock; read them with
// `Extensions/Android_App`, which gets the state from [android_app_state]. When the procedure returns the activity is finished.

#import "Basic";

#scope_file

// The temporary storage of the app's thread.
app_temporary_memory: [1048576] u8;

// The state the system's callbacks leave for the app's thread. There is one activity per process.
native_app: Android_App;

#program_export "ANativeActivity_onCreate"
activity_created :: (activity: *ANativeActivity, saved_state: *void, saved_state_size: u64) #c_call {
    app := *native_app;

    app.activity = activity;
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

set_state :: (app: *Android_App, state: APP_CMD) #c_call {
    pthread_mutex_lock(*app.mutex);
    app.activityState = cast(s32) state;
    pthread_cond_broadcast(*app.cond);
    pthread_mutex_unlock(*app.mutex);
}

activity_started :: (activity: *ANativeActivity) #c_call {
    set_state(cast(*Android_App) activity.instance, .START);
}

activity_resumed :: (activity: *ANativeActivity) #c_call {
    set_state(cast(*Android_App) activity.instance, .RESUME);
}

activity_paused :: (activity: *ANativeActivity) #c_call {
    set_state(cast(*Android_App) activity.instance, .PAUSE);
}

activity_stopped :: (activity: *ANativeActivity) #c_call {
    set_state(cast(*Android_App) activity.instance, .STOP);
}

activity_destroyed :: (activity: *ANativeActivity) #c_call {
    app := cast(*Android_App) activity.instance;

    pthread_mutex_lock(*app.mutex);
    app.destroyRequested = 1;
    pthread_cond_broadcast(*app.cond);
    pthread_mutex_unlock(*app.mutex);
    pthread_join(app.thread, null);
}

window_created :: (activity: *ANativeActivity, window: *ANativeWindow) #c_call {
    app := cast(*Android_App) activity.instance;

    pthread_mutex_lock(*app.mutex);
    app.window = window;
    pthread_cond_broadcast(*app.cond);
    pthread_mutex_unlock(*app.mutex);
}

// The window is the app's until this returns, so the thread must have let go of it first.
window_destroyed :: (activity: *ANativeActivity, window: *ANativeWindow) #c_call {
    app := cast(*Android_App) activity.instance;

    pthread_mutex_lock(*app.mutex);
    app.window = null;
    pthread_cond_broadcast(*app.cond);
    pthread_mutex_unlock(*app.mutex);
}

app_thread :: (data: *void) -> *void #c_call {
    app := cast(*Android_App) data;
    storage: Temporary_Storage;
    ctx: #Context;

    set_initial_data(*storage, app_temporary_memory.count, app_temporary_memory.data);
    ctx.temporary_storage = *storage;

    pthread_mutex_lock(*app.mutex);
    app.running = 1;
    pthread_cond_broadcast(*app.cond);
    pthread_mutex_unlock(*app.mutex);

    if WAIT_TILL_APP_IS_IN_FOREGROUND_TO_CALL_MAIN {
        pthread_mutex_lock(*app.mutex);
        while app.activityState != cast(s32) APP_CMD.RESUME && app.destroyRequested == 0 pthread_cond_wait(*app.cond, *app.mutex);
        pthread_mutex_unlock(*app.mutex);
    }

    if app.destroyRequested == 0 {
        push_context ctx {
            DEFINE_ANDROID_MAIN_AND_CALL_THIS();
        }

        // The app's procedure returned: end the activity, and wait for the system to say it is gone.
        ANativeActivity_finish(app.activity);

        pthread_mutex_lock(*app.mutex);
        while app.destroyRequested == 0 pthread_cond_wait(*app.cond, *app.mutex);

        pthread_mutex_unlock(*app.mutex);
    }

    return null;
}

#scope_export

// The state the activity's callbacks keep for the app's thread. It is here for `Extensions/Android_App`, which
// reads it under its lock; a program uses that module's procedures instead.
android_app_state :: () -> *Android_App {
    return *native_app;
}
