// The native-activity glue commands, through both module configurations. Only a device runs them.
A :: #import "Android"(DEFINE_ANDROID_MAIN_AND_CALL_THIS = entry);
Compact :: #import "Android"(USE_GLUE_NATIVE_PORT = false);
#import "Basic";

entry :: () {}

native_commands :: (app: *A.Android_App) {
    cmd := A.android_app_read_cmd(app);
    A.android_app_pre_exec_cmd(app, cmd);
    A.android_app_post_exec_cmd(app, cmd);
}

// The compact pointer must originate in the external runtime's live native
// record; never pass a standalone compact stack record to its SDK functions.
compact_commands :: (app: *Compact.Android_App) {
    cmd := Compact.android_app_read_cmd(app);
    Compact.android_app_pre_exec_cmd(app, cmd);
    Compact.android_app_post_exec_cmd(app, cmd);
}

main :: () {}
