// A `#run` that asks the environment: the module cannot be replayed from a cache.
#scope_file
libc :: #system_library "libc";
getenv :: (name: *u8) -> *u8 #foreign libc;

#scope_export

has_home :: #run () -> bool {
    return getenv("HOME") != null;
} ();
