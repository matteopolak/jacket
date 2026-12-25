// test: only(.WINDOWS)
// A Windows socket reports to one scheduler at a time: while one `io_run` has an operation out on it, another's
// operation on it fails with `.INVALID`, and works once the first is over.
#import "Basic";
#import "Thread";
Io :: #import "Extensions/Io";

Shared :: struct {
    listener: Io.Tcp_Listener;
    refused: Io.Io_Error;
}

main :: () {
    shared: Shared;

    Io.io_run((shared: *Shared) {
        error: Io.Io_Error;

        shared.listener, error = Io.tcp_listen("127.0.0.1:0");
        assert(error == .NONE, "listen: %", error);

        // An accept that stays out while another thread tries.
        waiting := Io.spawn((shared: *Shared) {
            _, error := Io.accept(shared.listener);
            assert(error == .CANCELED, "%", error);
        }, shared);

        Io.yield();

        thread: Thread;

        thread_init(*thread, (thread: *Thread) -> s64 {
            Io.io_run((shared: *Shared) {
                Io.with_deadline(5000, #code {
                    _, shared.refused = Io.accept(shared.listener);
                });
            }, cast(*Shared) thread.data);

            return 0;
        });

        thread.data = shared;
        thread_start(*thread);
        assert(thread_is_done(*thread, -1));
        thread_deinit(*thread);
        Io.cancel(waiting);
    }, *shared);

    assert(shared.refused == .INVALID, "the second io_run got %", shared.refused);

    Io.io_run((shared: *Shared) {
        address, _ := Io.local_address(shared.listener);

        Io.with_deadline(5000, #code {
            client, connected := Io.connect(address);
            server, accepted := Io.accept(shared.listener);

            assert(connected == .NONE && accepted == .NONE, "% %", connected, accepted);
            Io.close(client);
            Io.close(server);
        });

        Io.close(shared.listener);
    }, *shared);

    print("one at a time\n");
}

//= exit 0
//= stdout
//| one at a time
