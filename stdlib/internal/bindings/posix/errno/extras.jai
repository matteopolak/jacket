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

OS_Error_Code :: #type,isa s32;

errno :: inline () -> OS_Error_Code #no_context {
    return cast(OS_Error_Code) binding_errno_address().*;
}

set_errno :: inline (value: OS_Error_Code) #no_context {
    binding_errno_address().* = cast(s32) value;
}
