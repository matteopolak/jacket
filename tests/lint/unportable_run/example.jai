libc :: #library,system "libc";
fopen :: (path: *u8, mode: *u8) -> *void #foreign libc;
fclose :: (file: *void) -> s32 #foreign libc;

exists :: (path: string) -> bool {
    file := fopen(path.data, "r".data);
    if file fclose(file);
    return file != null;
}

HAS_VERSION_FILE :: #run exists("version.txt");

main :: () {
    #assert HAS_VERSION_FILE == HAS_VERSION_FILE;
}
