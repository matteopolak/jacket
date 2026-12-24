// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Sockets outlive the `io_run` that opened them: a later one, with no other running in between, reads, writes and
// accepts on them.
#import "Basic";
Io :: #import "Extensions/Io";

Sockets :: struct {
    listener: Io.Tcp_Listener;
    client, server: Io.Tcp_Stream;
}

connect_pair :: (sockets: *Sockets) {
    address, _ := Io.local_address(sockets.listener);
    error: Io.Io_Error;

    sockets.client, error = Io.connect(address);
    assert(error == .NONE, "connect: %", error);
    sockets.server, error = Io.accept(sockets.listener);
    assert(error == .NONE, "accept: %", error);
}

exchange :: (sockets: *Sockets) {
    buffer: [8] u8;
    count: s64;
    error: Io.Io_Error;

    Io.with_deadline(5000, #code {
        Io.write(sockets.client, "kept");
        count, error = Io.read(sockets.server, buffer);
    });

    assert(error == .NONE && string.{ count, buffer.data } == "kept", "% %", count, error);
}

main :: () {
    sockets: Sockets;

    Io.io_run((sockets: *Sockets) {
        error: Io.Io_Error;

        sockets.listener, error = Io.tcp_listen("127.0.0.1:0");
        assert(error == .NONE, "listen: %", error);
        connect_pair(sockets);
    }, *sockets);

    Io.io_run((sockets: *Sockets) {
        exchange(sockets);
        Io.close(sockets.client);
        Io.close(sockets.server);

        Io.with_deadline(5000, #code {
            connect_pair(sockets);
        });

        exchange(sockets);
        Io.close(sockets.client);
        Io.close(sockets.server);
        Io.close(sockets.listener);
    }, *sockets);

    print("kept\n");
}

//= exit 0
//= stdout
//| kept
