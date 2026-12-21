// How serious a message in the unified log is. `log stream` shows `INFO` and `DEBUG` messages only when asked to
// (`--level debug`).
Log_Level :: enum u8 {
    DEFAULT :: 0x00;
    INFO :: 0x01;
    DEBUG :: 0x02;
    ERROR :: 0x10;
    FAULT :: 0x11;
}

// Writes `text` to the unified log, in the subsystem `jai` and the category `category`, which `log stream --predicate
// 'category == "game"'` selects. `print` and `log` write there already (the categories `stdout` and `stderr`); use
// this for messages with a level and a category of their own.
//
// ```jai,no_run,only(ios)
// #import "Basic";
// #import "Extensions/iOS_App"(MAIN = app_main);
//
// // An example needs a `main` of its own to build; an app that imports the module as above gets the module's.
// main :: () {}
//
// app_main :: () {
//     log_write(.INFO, "game", "level loaded");
//     log_write(.ERROR, "game", tprint("lost % frames", 3));
// }
// ```
log_write :: (level: Log_Level, category: string, text: string) {
    log := Os_Log.open(temp_c_string(category));

    Os_Log.write(log, cast(Os_Log.Type) level, text.data, text.count);
}

#scope_file
Os_Log :: #import "internal/runtime/os-log";
