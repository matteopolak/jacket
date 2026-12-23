// The folder an app may write its own files to, where the system does not say it in the
// environment. Extensions/Android_App gives it when the activity starts and Extensions/Storage
// reads it; it is empty in any other program.

folder: *u8;

set_app_files_directory :: (path: *u8) #c_call {
    folder = path;
}

// The folder, or "" when nothing has set it. The string points into the system's own memory.
app_files_directory :: () -> string {
    if !folder return "";

    length := 0;

    while folder[length] length += 1;

    return .{ length, folder };
}
