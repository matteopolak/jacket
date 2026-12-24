// Ours: reading a stream to its end with no memory to read into is an error the caller gets
// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)") skip_on(.WINDOWS, reason = "Extensions/Io has no Windows implementation")
#import "Basic";
Io :: #import "Extensions/Io";

// Gives out blocks below `data` bytes.
refuse_large :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if (mode == .ALLOCATE || mode == .RESIZE) && size >= cast(s64) data return null;

    return context.default_allocator.proc(mode, size, old_size, old_memory, context.default_allocator.data);
}

// The first block of `read_all` holds 4096 bytes, and it doubles when full.
report :: (largest: s64) {
    near, far := Io.make_pipe();

    defer Io.close(near);
    defer Io.close(far);

    content: [6000] u8;

    Io.write(Io.writer_of(far), cast(string) content);
    Io.shutdown_write(far);

    refusing := Allocator.{ refuse_large, cast(*void) largest };
    data, error := Io.read_all(Io.reader_of(near),, refusing);

    print("% bytes, %\n", data.count, error);
}

main :: () {
    Io.io_run(() {
        report(4096);
        report(8192);
    });
}

//= stdout
//| 0 bytes, OUT_OF_MEMORY
//| 0 bytes, OUT_OF_MEMORY
