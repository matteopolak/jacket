// Written by hand beside the generated declarations.

#scope_file
libc :: #library,system "c"; @native(external)
#scope_export

strsignal :: (sig: s32) -> *u8 #foreign libc;
