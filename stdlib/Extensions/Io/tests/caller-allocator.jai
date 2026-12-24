// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// What the scheduler and its engine keep for later comes from their own allocators, not from the context of whichever
// fiber needed it first: an arena that call ran under can be reset and reused while IO goes on.
#import "Basic";
Io :: #import "Extensions/Io";

arena: [] u8;
used: s64;
retired: bool;

arena_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if mode != .ALLOCATE && mode != .RESIZE && mode != .FREE return null;

    assert(!retired, "% through an allocator that is gone", mode);

    if mode == .FREE return null;

    start := (used + 15) & ~15;

    assert(start + size <= arena.count, "the arena is full");

    used = start + size;

    result := arena.data + start;

    if mode == .RESIZE && old_memory memcpy(result, old_memory, min(old_size, size));

    return result;
}

// `count` of everything the scheduler keeps a list of.
use :: (count: int) {
    sleepers: Io.Wait_Group;
    streams: [..] Io.Tcp_Stream;
    listeners: [..] Io.Tcp_Listener;

    streams.allocator = temp;
    listeners.allocator = temp;

    for 1..count {
        listener, error := Io.tcp_listen("127.0.0.1:0");

        assert(error == .NONE, "listen: %", error);

        address, _ := Io.local_address(listener);
        client, connected := Io.connect(address);
        server, accepted := Io.accept(listener);

        assert(connected == .NONE && accepted == .NONE, "% %", connected, accepted);

        array_add(*listeners, listener);
        array_add(*streams, client);
        array_add(*streams, server);
    }

    // Reads that have to wait, each under a deadline.
    for i: 0..count - 1 {
        Io.add(*sleepers);
        Io.spawn((job: Job) {
            buffer: [4] u8;
            count: s64;
            error: Io.Io_Error;

            Io.with_deadline(5000, #code {
                count, error = Io.read(job.stream, buffer);
            });

            assert(error == .NONE && count == 1, "read: % %", count, error);
            Io.done(job.group);
        }, Job.{ streams[i * 2 + 1], *sleepers });
    }

    Io.sleep(5);

    for i: 0..count - 1 Io.write(streams[i * 2], "a");

    Io.wait(*sleepers);

    for 1..count Io.set_scheduler_local(cast(*void) (it + count * 1000), cast(*void) it, null);

    _, resolved := Io.resolve("localhost", 80);

    assert(resolved == .NONE, "resolve: %", resolved);

    data, read_error := Io.read_file(#file);

    assert(read_error == .NONE && data.count);
    free(data.data);

    for streams Io.close(it);
    for listeners Io.close(it);
}

Job :: struct {
    stream: Io.Tcp_Stream;
    group: *Io.Wait_Group;
}

main :: () {
    arena = NewArray(16 * 1024 * 1024, u8);

    Io.io_run(() {
        {
            push_allocator(arena_proc, null);

            use(1);
        }

        memset(arena.data, 0xAB, arena.count);
        retired = true;

        use(40);
    });

    print("kept\n");
}

//= exit 0
//= stdout
//| kept
