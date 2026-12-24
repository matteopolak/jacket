// test: skip_on(.WASM, reason = "needs the Http server and router, which are not built for wasm")
// What a connection keeps allocated while it waits for its next request.
#import "Basic"()(MEMORY_DEBUGGER = true, VISUALIZE_MEMORY_DEBUGGER = false);
#import "Extensions/Http";
Io :: #import "Extensions/Io";

CONNECTIONS :: 8;
UPLOAD_SIZE :: 1_000_000;

size_of_body :: (body: *Body) -> string, Http_Error {
    bytes, error := read_all(body);

    if error.kind != .NONE return "", error;

    return tprint("%", bytes.count), .{};
}

live_bytes :: () -> s64 {
    report := make_leak_report(.{ scan_global_memory_to_remove_leaks = false, scan_leaks_to_combine = false });
    total: s64;

    for report.sorted_summaries total += it.bytes;

    return total;
}

// Sends a chunked body and reads the answer, leaving the connection open.
upload :: (stream: Io.Tcp_Stream, body: string) {
    _, error := Io.write(stream, tprint("POST /size HTTP/1.1\r\nHost: t\r\nTransfer-Encoding: chunked\r\n\r\nf4240\r\n%\r\n0\r\n\r\n", body));

    assert(error == .NONE);

    buffer: [512] u8;
    count, read_error := Io.read(stream, buffer);

    assert(read_error == .NONE && count > 0);
}

main :: () {
    #if OS == .WASM return;
    else {
        Io.io_run(() {
            app: App;
            app.config.address = "127.0.0.1:0";
            app.config.handle_signals = false;

            post(*app, "/size", size_of_body);

            server, error := start(*app);

            assert(error.kind == .NONE);

            data := NewArray(UPLOAD_SIZE, u8);

            for *data it.* = #char "u";

            streams: [CONNECTIONS] Io.Tcp_Stream;

            for *streams {
                connect_error: Io.Io_Error;
                it.*, connect_error = Io.connect(server.address);
                assert(connect_error == .NONE);
            }

            before := live_bytes();

            for streams upload(it, string.{ data.count, data.data });

            reset_temporary_storage();
            Io.sleep(100);

            grown := live_bytes() - before;

            if grown >= UPLOAD_SIZE {
                print("FAIL: % idle connections keep % bytes after an upload each\n", CONNECTIONS, grown);
                exit(1);
            }

            for streams Io.close(it);

            stop(server);
            wait(server);
            close(*server);
            print("ok\n");
        });
    }
}

//= exit 0
