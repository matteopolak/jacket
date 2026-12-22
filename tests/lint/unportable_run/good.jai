libc :: #library,system "libc";
fopen :: (path: *u8, mode: *u8) -> *void #foreign libc;
fclose :: (file: *void) -> s32 #foreign libc;
malloc :: (size: u64) -> *void #foreign libc;
free :: (memory: *void) #foreign libc;

exists :: (path: string) -> bool {
    file := fopen(path.data, "r".data);
    if file fclose(file);
    return file != null;
}

// Runs on the machine compiling, with its own C library.
HAS_VERSION_FILE :: #run,host exists("version.txt");

// Every machine answers memory calls.
#run free(malloc(16));

// The call is never made: no target is wasm here.
#run {
    if OS == .WASM exists("version.txt");
}

main :: () {
    #assert HAS_VERSION_FILE == HAS_VERSION_FILE;
}
