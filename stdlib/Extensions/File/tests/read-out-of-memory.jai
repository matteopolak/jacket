// Ours: reading a whole file that there is no memory for is a failure the caller gets
// test: skip_on(.WASM, reason = "needs a filesystem")
#import "Basic";
F :: #import "Extensions/File";

// Gives out blocks below `data` bytes, so the file can be opened and a first small block had.
refuse_large :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if (mode == .ALLOCATE || mode == .RESIZE) && size >= cast(s64) data return null;

    return context.default_allocator.proc(mode, size, old_size, old_memory, context.default_allocator.data);
}

report :: (path: string, largest: s64) {
    refusing := Allocator.{ refuse_large, cast(*void) largest };
    bytes, failure := F.read_all(path,, refusing);

    print("% bytes, %\n", bytes.count, failure.error);
}

main :: () {
    folder, made := F.make_temp_dir("jai-file-memory-");

    assert(!F.failed(made));
    defer F.remove_temp_dir(*folder);

    path := F.join(folder.path, "big.bin");
    content := NewArray(100000, u8);

    assert(!F.failed(F.write_all(path, content)));
    // The first block.
    report(path, 50000);

    // A file whose size the system reports as 0, so the block grows as it is read.
    #if OS == .LINUX report("/proc/self/maps", 100);
    else print("0 bytes, OUT_OF_MEMORY\n");
}

//= stdout
//| 0 bytes, OUT_OF_MEMORY
//| 0 bytes, OUT_OF_MEMORY
