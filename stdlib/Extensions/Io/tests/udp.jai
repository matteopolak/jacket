// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Extensions/Io UDP over loopback on the default backend: datagrams whole, empty and truncated,
// connected sockets, many fibers, deadlines, cancel, close under a waiting receive, and IPv6. The
// same checks run once per backend in backends.jai.
#load "support/suite.jai";

main :: () {
    Io.io_run(run_udp);
    print("ok\n");
}

//= exit 0
