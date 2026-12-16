// Written by hand beside the generated declarations: `errno`, which the C library reaches through a function whose
// name depends on the system.

#scope_file
#if OS == .MACOS || OS == .IOS {
    binding_errno_address :: () -> *s32 #foreign libc "__error";
} else #if OS == .ANDROID {
    binding_errno_address :: () -> *s32 #foreign libc "__errno";
} else {
    binding_errno_address :: () -> *s32 #foreign libc "__errno_location";
}

libc :: #library,system "c"; @native(external)
#scope_export

// The type of an error number: the values `errno` holds and the `E` constants name.
// Sources: [@52gearsent-svg/focus, src/build_system_unix.jai:312]
OS_Error_Code :: #type,isa s32;

// The error number of the calling thread, set by the last C library call that failed.
// Sources: [@spec-macos-sdk-sys-errno-h, errno]
errno :: inline () -> OS_Error_Code #no_context {
    return cast(OS_Error_Code) binding_errno_address().*;
}
