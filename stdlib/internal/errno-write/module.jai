// Sets `errno` of the calling thread, for library code that must tell a C call that failed from one that ran out of results.
Posix_Errno_Types :: #import "internal/bindings/posix/errno";

// Sets the error number of the calling thread.
set_errno :: inline (value: Posix_Errno_Types.OS_Error_Code) #no_context {
    address().* = cast(s32) value;
}

#scope_file
// The C library reaches `errno` through a function whose name depends on the system.
#if OS == .MACOS || OS == .IOS {
    address :: Posix_Errno_Types.__error;
} else #if OS == .ANDROID {
    address :: Posix_Errno_Types.__errno;
} else {
    address :: Posix_Errno_Types.__errno_location;
}
