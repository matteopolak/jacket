// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Ours: a reader or writer of a closed TCP stream stays closed when the system gives its number to the next socket,
// on 32-bit targets too.
#import "Basic";
Io :: #import "Extensions/Io";

main :: () {
    Io.io_run(() {
        listener, listen_error := Io.tcp_listen("127.0.0.1:0");

        assert(listen_error == .NONE, "listen: %", listen_error);

        address := Io.local_address(listener);
        client, _ := Io.connect(address);
        first, _ := Io.accept(listener);
        reader := Io.reader_of(first);
        writer := Io.writer_of(first);

        Io.close(first);
        Io.close(client);

        other, _ := Io.connect(address);
        second, _ := Io.accept(listener);

        _, sent := Io.write(other, "private");

        assert(sent == .NONE, "send: %", sent);

        buffer: [16] u8;
        count, error := Io.read(reader, buffer);

        assert(error == .CLOSED && count == 0, "read from the next socket: % %", count, error);

        _, written := Io.write(writer, "stray");

        assert(written == .CLOSED, "write to the next socket: %", written);

        Io.close(second);
        Io.close(other);
        Io.close(listener);
        print("ok\n");
    });
}

//= stdout
//| ok
