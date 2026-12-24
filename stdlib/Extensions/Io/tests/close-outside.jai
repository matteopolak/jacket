// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// `close(now = true)` works outside `io_run`, as a `Local_Drop` needs: the port is free again afterwards.
#import "Basic";
Io :: #import "Extensions/Io";

kept: Io.Tcp_Listener;
address: Io.Address;

main :: () {
    Io.io_run(() {
        kept = Io.tcp_listen("127.0.0.1:0");
        address = Io.local_address(kept);
    });

    assert(Io.close(kept, now = true) == .NONE);
    assert(Io.close(kept, now = true) == .CLOSED);

    Io.io_run(() {
        again, error := Io.tcp_listen(address);

        assert(error == .NONE, "relisten: %", error);
        Io.close(again);
    });

    print("closed\n");
}

//= exit 0
//= stdout
//| closed
