// Asks the operating system about the machine, the user and the running program.
//
// - [get_username], [get_home_directory] and [get_machinename] for who and where.
// - [get_path_of_running_executable] for the program's own path.
// - [get_number_of_processors] for how many cores there are.
// - [get_error_value] and [get_error_string] for the last OS error.
//
// Strings returned here live in temporary storage; copy one to keep it.
//
// ```jai
// path := get_path_of_running_executable();
// assert(path.count > 0);
// ```

// test: skip_on(.WASM, reason = "System has no wasm target")

#assert OS == .WINDOWS || OS == .MACOS || OS == .LINUX || OS == .ANDROID;

#if CPU == .X64 M64 :: #import "Machine_X64";

#if OS == .WINDOWS {
    Windows :: #import "Windows";
    #load "windows.jai";

    // Returns the last error code the operating system set: `errno` on Unix, `GetLastError` on Windows. Read it right after the call that failed.
    //
    // ```jai
    // description := get_error_string(get_error_value());
    // assert(description.count >= 0);
    // ```
    // Sources: [@rluba/wait_group, module.jai:580], [@pursche/wait_group, module.jai:763], [@rluba/hyperserve, module.jai:1824]
    get_error_value :: Windows.GetLastError;
} else {
    #load "unix.jai";

    // Returns the last error code the operating system set: `errno` on Unix, `GetLastError` on Windows. Read it right after the call that failed.
    // Sources: [@rluba/wait_group, module.jai:580], [@pursche/wait_group, module.jai:763], [@rluba/hyperserve, module.jai:1824]
    get_error_value :: P.errno;
}

#scope_file
#if OS != .WINDOWS P :: #import "POSIX";
