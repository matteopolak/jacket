// Sets `errno` of the calling thread, for library code that must tell a C call that failed from one that ran out of results.
Posix_Errno_Types :: #import "internal/bindings/posix/errno";

// Sets the error number of the calling thread.
set_errno :: inline (value: Posix_Errno_Types.OS_Error_Code) #no_context {
    address().* = cast(s32) value;
}

#scope_file
#if OS == .MACOS || OS == .IOS {
    address :: () -> *s32 #foreign libc "__error";
} else #if OS == .ANDROID {
    address :: () -> *s32 #foreign libc "__errno";
} else {
    address :: () -> *s32 #foreign libc "__errno_location";
}

libc :: #library,system "c"; @native(external)
