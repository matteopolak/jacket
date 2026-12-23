libc :: #library,system "libc";
access :: (path: *u8, mode: s32) -> s32 #foreign libc;

exists :: (path: string) -> bool {
    return access(path.data, 0) == 0;
}

HAS_VERSION_FILE :: #run exists("version.txt");

main :: () {
    #assert HAS_VERSION_FILE == HAS_VERSION_FILE;
}
