// How serious a message in the system log is. `adb logcat` shows them with the letter of the case.
Log_Priority :: enum s32 {
    VERBOSE :: 2;
    DEBUG :: 3;
    INFO :: 4;
    WARN :: 5;
    ERROR :: 6;
    FATAL :: 7;
}

// Writes `text` to the system log with a priority and a `tag` that `adb logcat -s tag` selects. It returns false when
// the system did not take the message (a message below the log's minimum priority).
//
// ```jai,no_run,only(android)
// #import "Basic";
// Android :: #import "Android"()(DEFINE_ANDROID_MAIN_AND_CALL_THIS = app_main);
// #import "Extensions/Android_App";
//
// // The program needs a `main` to be built as an example; the app starts in `app_main`.
// main :: () {}
//
// app_main :: () {
//     log_write(.INFO, "game", "level loaded");
//     log_write(.ERROR, "game", tprint("lost % frames", 3));
// }
// ```
log_write :: (priority: Log_Priority, tag: string, text: string) -> bool {
    return Android.__android_log_write(cast(s32) priority, temp_c_string(tag), temp_c_string(text)) > 0;
}
