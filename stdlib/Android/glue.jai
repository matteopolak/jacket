// The names the module gives the activity glue's C declarations, and the glue's own entry points when the
// program links the C glue instead of the module's port of it.

#scope_file

lib_glue :: #library,system "android_native_app_glue"; @native(external)

#scope_export

// Handles a lifecycle command of the activity.
Android_Command_Proc :: #type (app: *Android_App, cmd: s32);

// Handles an input event; returns whether it did.
Android_Input_Proc :: #type (event: *AInputEvent) -> handled: bool;

// Whether the module warns when an asset hides another with the same name.
ANDROID_WARN_ABOUT_SHADOWED_ASSETS :: WARN_ABOUT_SHADOWED_ASSETS;

#if !USE_GLUE_NATIVE_PORT {
    // Reads the next lifecycle command the C glue queued for `android_app`, or -1 when it could not.
    android_app_read_cmd :: (android_app: *Android_App) -> s8 #foreign lib_glue;

    // Applies the part of `cmd` that must happen before the app handles it.
    android_app_pre_exec_cmd :: (android_app: *Android_App, cmd: s8) -> void #foreign lib_glue;

    // Applies the part of `cmd` that must happen after the app has handled it.
    android_app_post_exec_cmd :: (android_app: *Android_App, cmd: s8) -> void #foreign lib_glue;
}
