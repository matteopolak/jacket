// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// A fiber that waits on a socket returns `.CLOSED` when another thread closes it, inside `io_run` or outside.
#import "Basic";
#import "Thread";
Io :: #import "Extensions/Io";

Shared :: struct {
    listener: Io.Tcp_Listener;
    stream: Io.Tcp_Stream;
    waiting: Semaphore;
    step: Closing;
}

Closing :: enum {
    STREAM;
    STREAM_NOW;
    LISTENER;
}

closer :: (thread: *Thread) -> s64 {
    shared := cast(*Shared) thread.data;

    wait_for(*shared.waiting);
    sleep_milliseconds(50); // the reader has parked and its thread waits in the kernel

    if shared.step == {
        case .STREAM;
            Io.io_run((shared: *Shared) {
                assert(Io.close(shared.stream) == .NONE);
            }, shared);
        case .STREAM_NOW; assert(Io.close(shared.stream, now = true) == .NONE);
        case .LISTENER;
            Io.io_run((shared: *Shared) {
                assert(Io.close(shared.listener) == .NONE);
            }, shared);
    }

    return 0;
}

reader :: (shared: *Shared) {
    listener, error := Io.tcp_listen("127.0.0.1:0");

    assert(error == .NONE);

    address := Io.local_address(listener);
    client, connected := Io.connect(address);

    assert(connected == .NONE);

    defer Io.close(client);

    shared.listener = listener;
    shared.stream, error = Io.accept(listener);
    assert(error == .NONE);
    signal(*shared.waiting);

    Io.with_deadline(3000, #code {
        if shared.step == .LISTENER {
            _, ended := Io.accept(listener);

            assert(ended == .CLOSED, "an accept whose listener another thread closed: %", ended);
            Io.close(shared.stream);
        } else {
            buffer: [8] u8;
            _, ended := Io.read(shared.stream, buffer);

            assert(ended == .CLOSED, "% by another thread: %", shared.step, ended);
            Io.close(listener);
        }
    });
}

main :: () {
    for step: Closing.[.STREAM, .STREAM_NOW, .LISTENER] {
        shared: Shared;
        shared.step = step;

        init(*shared.waiting);
        defer destroy(*shared.waiting);

        thread: Thread;

        assert(thread_init(*thread, closer));
        thread.data = *shared;
        thread_start(*thread);

        Io.io_run(reader, *shared);

        while !thread_is_done(*thread) sleep_milliseconds(1);

        thread_deinit(*thread);
        print("% passed\n", step);
    }
}

//= exit 0
