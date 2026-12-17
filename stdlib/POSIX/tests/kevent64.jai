// test: only(.MACOS)
// `kevent64` takes events whose filter and flags are enums: a pipe that was written to reports a read event.
#import "Basic";
P :: #import "POSIX";

main :: () {
    #assert size_of(P.Kevent64) == 48;

    queue := P.kqueue();

    assert(queue >= 0, "kqueue");

    ends: [2] s32;

    assert(P.pipe(*ends) == 0, "pipe");

    change: P.Kevent64;
    change.ident = cast(u64) ends[0];
    change.filter = .READ;
    change.flags = .ADD;
    assert(P.kevent64(queue, *change, 1, null, 0, 0, null) == 0, "register the read end");

    byte: u8 = 1;

    assert(P.write(ends[1], *byte, 1) == 1, "write");

    events: [1] P.Kevent64;
    timeout := P.timespec.{ 1, 0 };
    count := P.kevent64(queue, null, 0, events.data, 1, 0, *timeout);

    print("events %, filter %, data %\n", count, events[0].filter, events[0].data);
    assert(count == 1, "one event");
    assert(events[0].filter == .READ, "a read event");
    assert(events[0].ident == cast(u64) ends[0], "of the read end");
    assert(events[0].data == 1, "with one byte waiting");

    P.close(ends[0]);
    P.close(ends[1]);
    P.close(queue);
    print("ok\n");
}

// Ours: POSIX binding generated from the C library headers
//= exit 0
