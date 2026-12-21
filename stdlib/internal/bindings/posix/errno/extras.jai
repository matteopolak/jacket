// Written by hand beside the generated declarations: `errno`, which the C library reaches through a function whose
// name depends on the system (each declared by the generated part).

// The type of an error number: the values `errno` holds and the `E` constants name.
// Sources: [@52gearsent-svg/focus, src/build_system_unix.jai:312]
OS_Error_Code :: #type,isa s32;

// The error number of the calling thread, set by the last C library call that failed.
// Sources: [@spec-macos-sdk-sys-errno-h, errno]
errno :: inline () -> OS_Error_Code #no_context {
    #if OS == .MACOS || OS == .IOS {
        return cast(OS_Error_Code) __error().*;
    } else #if OS == .ANDROID {
        return cast(OS_Error_Code) __errno().*;
    } else {
        return cast(OS_Error_Code) __errno_location().*;
    }
}
