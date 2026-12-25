// The server: one listener per scheduler, one fiber per connection, requests read through the
// codec and answered one after another on the connection (pipelined requests are answered in
// order and their responses written together).
//
// ```jai,ignore
// error := serve(*app);              // production: every core, Ctrl-C drains connections
// if error.kind != .NONE { print("%\n", error_text(error)); exit(1); }
//
// server, error := start(*app);      // inside Io.io_run: tests and programs that do more
// ...
// stop(server);
// wait(server);
// close(*server);
// ```

// Why a server did not start (`Serve_Error.kind`), with `.NONE` for success. The comments say what each kind points at. Routes are
// checked when the server starts, not when they are added, so a conflict shows up here.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// hello :: () -> string {
//     return "hello";
// }
//
// app: App;
//
// main :: () {
//     // Two routes that match the same requests.
//     get(*app, "/a/{x}", hello);
//     get(*app, "/a/{y}", hello);
//
//     Io.io_run(() {
//         server, error := start(*app);
//         assert(server == null);
//         assert(error.kind == .INVALID_ROUTES);
//     });
//
//     free(*app);
// }
// ```
Serve_Error_Kind :: enum u8 {
    NONE;
    INVALID_ROUTES; // two routes match the same requests; `message` names them
    INVALID_TLS; // `config.tls` has no certificate and key, or `Tls.tls_config_init` was not called on it
    CANNOT_LISTEN; // the address is taken, malformed or not allowed; `io_error` says why
}

// Why a server did not start. A `kind` of `.NONE` is success.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// hello :: () -> string {
//     return "hello";
// }
//
// app: App;
//
// main :: () {
//     // Two routes that match the same requests.
//     get(*app, "/a/{x}", hello);
//     get(*app, "/a/{y}", hello);
//
//     Io.io_run(() {
//         server, error := start(*app);
//         assert(server == null && error.kind == .INVALID_ROUTES);
//         assert(error.message.count > 0); // names the two routes
//         assert(error.io_error == .NONE); // only `.CANNOT_LISTEN` has one
//     });
//
//     free(*app);
// }
// ```
Serve_Error :: struct {
    kind: Serve_Error_Kind;
    message: string; // in the temporary allocator of the caller
    io_error: Io.Io_Error; // for `.CANNOT_LISTEN`
}

// A one-line description of why the server did not start.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// hello :: () -> string {
//     return "hello";
// }
//
// app: App;
//
// main :: () {
//     // Two routes that match the same requests.
//     get(*app, "/a/{x}", hello);
//     get(*app, "/a/{y}", hello);
//
//     Io.io_run(() {
//         server, error := start(*app);
//         assert(error_text(error) == error.message);
//         assert(error_text(Serve_Error.{}) == "no error");
//     });
//
//     free(*app);
// }
// ```
error_text :: (error: Serve_Error) -> string {
    if error.kind == .NONE return "no error";

    return error.message;
}

// One scheduler's listener and its connections, as [start] returns it.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// hello :: () -> string {
//     return "hello";
// }
//
// app: App;
//
// main :: () {
//     get(*app, "/hello", hello);
//     app.config.address = "127.0.0.1:0"; // any free port
//
//     Io.io_run(() {
//         server, error := start(*app);
//         assert(error.kind == .NONE);
//
//         assert(server.app == *app);
//         assert(server.address.port != 0); // the port the system picked
//         assert(!server.stopping);
//
//         stop(server);
//         wait(server);
//         close(*server);
//     });
//
//     free(*app);
// }
// ```
Server :: struct {
    app: *App;
    listener: Io.Tcp_Listener;
    address: Io.Address; // where it listens (the real port when the config asked for 0)
    stopping: bool;

    // Connections that are open, for graceful shutdown.
    connections: *Connection;
    count: int;

    // The TLS config connections are accepted with: `config.tls`, or without `h2` in its ALPN list
    // when `config.http2` is off (then `own_tls` is that copy, and the server frees it).
    tls: *Tls.Tls_Config;
    own_tls: *Tls.Tls_Config;

    dates: Date_Cache;
    finished: Io.Wait_Group;
    served: s64; // requests answered, for tests and logs
}

#scope_module

Connection :: struct {
    next: *Connection;
    previous: *Connection;
    server: *Server;
    stream: Link;
    socket: Io.Tcp_Stream; // the socket under `stream`, when `over_tcp`
    over_tcp: bool;
    fiber: Io.Fiber_Handle;
    secure: bool; // the TLS handshake is still to be done (`config.tls`)
    idle: bool; // waiting for the first byte of a request: safe to cut off
    h2: *H2_Conn; // set while the connection speaks HTTP/2

    // The request being handled. It lives here, not on the fiber's stack, so a connection that
    // stays open does not touch one more page of stack for it (a page is 16 KiB on some systems).
    frame: Request_Frame;
    parser: Parser;
}

#scope_export

// Starts listening on the running scheduler (call it inside `Io.io_run`, from a fiber) and
// returns at once; connections are served by fibers of this scheduler. Fails if the address
// cannot be bound, the routes conflict or `config.tls` is not usable. `stop` and `wait` end it.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// app: App;
//
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     get(*app, "/hello", hello);
//     app.config.address = "127.0.0.1:0"; // any free port
//
//     Io.io_run(() {
//         server, error := start(*app);
//         assert(error.kind == .NONE);
//
//         client: Client;
//         response, _ := get(*client, tprint("%/hello", server_url(server)));
//         text, _ := read_text(*response);
//         assert(text == "hello");
//         close(*response);
//
//         stop(server);
//         wait(server);
//         close(*server);
//     });
// }
// ```
start :: (app: *App) -> *Server, Serve_Error {
    return start_listening(app, false);
}

#scope_module

// `start`, with a listener that shares its port with those of the other threads of `serve`.
start_listening :: (app: *App, reuse_port: bool) -> *Server, Serve_Error {
    invalid := check_app(app);

    if invalid.kind != .NONE return null, invalid;

    tls, own_tls, tls_error := server_tls(app);

    if tls_error.kind != .NONE return null, tls_error;

    listener, error := Io.tcp_listen(app.config.address, reuse_port = reuse_port);

    if error != .NONE {
        free_own_tls(own_tls);

        failure: Serve_Error;

        failure.kind = .CANNOT_LISTEN;
        failure.io_error = error;
        failure.message = tprint("cannot listen on %: %", app.config.address, error);

        return null, failure;
    }

    server := New(Server);

    server.app = app;
    server.listener = listener;
    server.tls = tls;
    server.own_tls = own_tls;

    address, _ := Io.local_address(listener);

    server.address = address;

    // The accept fiber and the drain reserved for stop each retain the handle.
    Io.add(*server.finished, 2);

    Io.spawn(accept_loop, server);

    return server, .{};
}

#scope_export

// The `http://host:port` (`https://` with `config.tls`) the server is reachable at (a wildcard
// address shows as 127.0.0.1).
//
// ```jai,skip_on(wasm)
// #import "String";
//
// Io :: #import "Extensions/Io";
//
// hello :: () -> string {
//     return "hello";
// }
//
// app: App;
//
// main :: () {
//     get(*app, "/hello", hello);
//     app.config.address = "127.0.0.1:0"; // any free port
//
//     Io.io_run(() {
//         server, error := start(*app);
//         assert(error.kind == .NONE);
//
//         url := server_url(server);
//         assert(begins_with(url, "http://127.0.0.1:"));
//
//         stop(server);
//         wait(server);
//         close(*server);
//     });
//
//     free(*app);
// }
// ```
server_url :: (server: *Server) -> string {
    address := server.address;

    if address.family == .IPV4 && address.bytes[0] == 0 && address.bytes[1] == 0 && address.bytes[2] == 0 && address.bytes[3] == 0 {
        address.bytes[0] = 127;
        address.bytes[3] = 1;
    }

    return tprint("%://%", ifx server.app.config.tls then "https" else "http", Io.address_to_string(address));
}

// Starts the graceful shutdown: no new connections, idle ones close, requests in progress finish
// (up to `config.shutdown_timeout`, then the connections are cut). Returns at once; `wait`
// returns when it is done.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// hello :: () -> string {
//     return "hello";
// }
//
// app: App;
//
// main :: () {
//     get(*app, "/hello", hello);
//     app.config.address = "127.0.0.1:0"; // any free port
//
//     Io.io_run(() {
//         server, error := start(*app);
//         assert(error.kind == .NONE);
//
//         stop(server); // returns at once
//         assert(server.stopping);
//         stop(server); // stopping twice is fine
//
//         wait(server);
//         close(*server);
//     });
//
//     free(*app);
// }
// ```
stop :: (server: *Server) {
    if server.stopping return;

    server.stopping = true;

    Io.close(server.listener);

    Io.spawn(drain, server);
}

// Blocks the calling fiber until the server has stopped and its connections are gone. The
// `Server` handle stays valid for diagnostics. `close` releases it after
// every internal fiber and HTTP/2 connection has released its reference.
//
// ```jai,skip_on(wasm)
// Io :: #import "Extensions/Io";
//
// hello :: () -> string {
//     return "hello";
// }
//
// app: App;
//
// main :: () {
//     get(*app, "/hello", hello);
//     app.config.address = "127.0.0.1:0"; // any free port
//
//     Io.io_run(() {
//         server, error := start(*app);
//         assert(error.kind == .NONE);
//
//         stop(server);
//         wait(server); // returns when the connections are gone
//         assert(server.count == 0);
//
//         close(*server);
//     });
//
//     free(*app);
// }
// ```
wait :: (server: *Server) {
    if server.finished.count == 0 return;

    // A void join must not return early with live references when its caller's
    // deadline/cancellation has fired. Shutdown still cancels cooperative handlers.
    Io.with_grace(Io.NO_DEADLINE, #code {
        Io.wait(*server.finished);
    });
}

// Stops, joins and releases an owned Server handle, clearing the caller's pointer.
// Active servers require their owning Io scheduler. After this returns, no alias
// of the old pointer may be used; caller-owned App/state/TLS configs can be freed.
// Safe to call again on the cleared pointer.
//
// ```jai,ignore
// server, error := start(*app);
// // Serve requests on this scheduler, then:
// close(*server);
// ```
close :: (server: **Server) {
    owned := server.*;
    if !owned return;

    stop(owned);
    wait(owned);
    assert(owned.count == 0);
    free(owned);
    server.* = null;
}

#scope_module

// Whether the app can be served at all: no route conflicts and a usable TLS configuration.
check_app :: (app: *App) -> Serve_Error {
    error: Serve_Error;

    if app.setup_errors.count {
        error.kind = .INVALID_ROUTES;

        builder: String_Builder;

        for app.setup_errors {
            if it_index > 0 append(*builder, "; ");

            append(*builder, it);
        }

        error.message = builder_to_string(*builder,, temp);
    } else if app.config.tls && !Tls.can_accept(app.config.tls) {
        error.kind = .INVALID_TLS;
        error.message = "config.tls has no certificate and key, or Tls.tls_config_init was not called on it";
    }

    return error;
}

accept_loop :: (server: *Server) {
    defer Io.done(*server.finished);

    while !server.stopping {
        stream, error := Io.accept(server.listener);

        if error == .CLOSED || error == .CANCELED break;

        if error != .NONE {
            // Out of descriptors or memory: wait for connections to end.
            Io.sleep(20);

            continue;
        }

        adopt(server, tcp_link(stream), server.tls != null, *stream);
    }
}

// Serves `stream` on a new fiber of the running scheduler. With `secure` the fiber first does the
// TLS handshake (`config.tls`) on it.
adopt :: (server: *Server, stream: Link, secure := false, socket: *Io.Tcp_Stream = null) {
    connection := New(Connection);

    connection.server = server;
    connection.stream = stream;
    connection.secure = secure;

    if socket {
        connection.socket = socket.*;
        connection.over_tcp = true;
    }

    connection.next = server.connections;

    if server.connections server.connections.previous = connection;

    server.connections = connection;
    server.count += 1;

    connection.fiber = Io.spawn(serve_connection, connection);
}

drain :: (server: *Server) {
    limit := now_ms() + server.app.config.shutdown_timeout;
    forced := false;

    while server.count > 0 {
        connection := server.connections;

        while connection {
            // An HTTP/2 connection is told first, so its client stops opening streams.
            if connection.h2 h2_shutdown(connection.h2);

            if connection.idle || forced Io.cancel(connection.fiber);

            connection = connection.next;
        }

        if !forced && now_ms() >= limit forced = true;

        Io.sleep(5);
    }

    free_own_tls(server.own_tls);

    server.own_tls = null;

    Io.done(*server.finished);
}

// The config connections are accepted with. With `http2` off it is a copy of `config.tls` that does
// not list `h2`, so clients that offer it fall back to HTTP/1.1 instead of being refused.
server_tls :: (app: *App) -> *Tls.Tls_Config, *Tls.Tls_Config, Serve_Error {
    tls := app.config.tls;

    if !tls || app.config.http2 return tls, null, .{};

    offered := false;

    for tls.alpn if it == "h2" offered = true;

    if !offered return tls, null, .{};

    copy := New(Tls.Tls_Config);

    copy.* = tls.*;
    copy.native = null;

    kept: [..] string;

    for tls.alpn {
        if it != "h2" array_add(*kept, it);
    }

    copy.alpn = kept;

    init_error := Tls.tls_config_init(copy);

    if init_error.kind != .NONE {
        free(kept.data);
        free(copy);

        failure: Serve_Error;

        failure.kind = .INVALID_TLS;
        failure.message = tprint("config.tls cannot be used without h2: %", Tls.error_text(init_error));

        return null, null, failure;
    }

    return copy, copy, .{};
}

free_own_tls :: (copy: *Tls.Tls_Config) {
    if !copy return;

    kept := copy.alpn.data;

    Tls.tls_config_free(copy);
    free(kept);
    free(copy);
}

now_ms :: () -> s64 {
    return to_milliseconds(current_time_monotonic());
}

// Route-selected handoff: all upgraded protocols use the same ownership and buffering boundary.
upgrade_connection :: (connection: *Connection, stream: Link, head: *Head, response: *Response, pending: [] u8, out: *[..] u8) -> bool {
    if !response.upgrade return false;

    protocol, found := find_header(response.headers, "Upgrade");
    offered, _ := find_header(head.headers, "Upgrade");

    if !found || !head.upgrade || head.version != .HTTP_1_1 || head.body != .NONE || response.status != 101 || response.source || response.body.count || !has_token(offered, protocol) {
        response.* = text("invalid protocol upgrade", 400);
        return false;
    }

    _, ok := write_response_head(out, 101, response.headers, 0);
    if !ok return true;

    error: Io.Io_Error;

    Io.with_deadline(within(connection.server.app.config.write_timeout), #code {
        _, error = Io.write(stream.writer, out.*);
    });
    if error == .NONE response.upgrade(stream, pending, response.upgrade_data);

    return true;
}

// Runs the TLS handshake of a new connection, which has `header_timeout` to finish it, and returns
// the link that carries HTTP from here on (or, when the connection must be dropped, the link to
// close). The protocol is chosen here too: ALPN `http/1.1` (or none) speaks HTTP/1.1, and `h2`
// HTTP/2, which the third result says.
accept_tls :: (connection: *Connection) -> Link, bool, bool {
    config := *connection.server.app.config;
    link := connection.stream;

    stream: *Tls.Tls_Stream;
    error: Tls.Tls_Error;

    Io.with_deadline(within(config.header_timeout), #code {
        stream, error = Tls.tls_accept(connection.server.tls, link.reader, link.writer);
    });

    if error.kind != .NONE {
        if config.log_requests print("TLS handshake from % failed: %\n", Io.address_to_string(link.peer), Tls.error_text(error));

        return link, false, false;
    }

    secured: Link;

    secured.reader = Tls.reader_of(stream);
    secured.writer = Tls.writer_of(stream);
    secured.peer = link.peer;

    alpn := Tls.alpn_protocol(stream);

    if !choose_protocol(alpn, config.http2) {
        if config.log_requests print("TLS connection from % negotiated ALPN %, which this server does not speak\n", Io.address_to_string(link.peer), alpn);

        return secured, false, false;
    }

    return secured, true, alpn == "h2";
}

// Whether the connection can speak the protocol ALPN chose: HTTP/1.1, or HTTP/2 unless the
// config turned it off.
choose_protocol :: (alpn: string, http2: bool) -> bool {
    return alpn.count == 0 || alpn == "http/1.1" || (alpn == "h2" && http2);
}

serve_connection :: (connection: *Connection) { // jailint: allow(cognitive_complexity)
    server := connection.server;
    app := server.app;
    config := *app.config;
    stream := connection.stream;

    defer {
        // Leave the list, then close: a fiber cut off by shutdown can still close.
        if connection.previous connection.previous.next = connection.next;
        else server.connections = connection.next;

        if connection.next connection.next.previous = connection.previous;

        server.count -= 1;

        free(connection);
    }

    if connection.secure {
        secured, ok, h2 := accept_tls(connection);

        // A client that fails the handshake is dropped without an answer: there is no HTTP yet.
        // `secured` is then the link to close: the TCP one, or the TLS one when it is up.
        if !ok {
            close(secured);

            return;
        }

        stream = secured;

        if h2 {
            serve_h2(connection, stream);

            close(stream);

            return;
        }
    }

    // Set once the connection's last response is written.
    answered_last := false;

    defer {
        // A TLS stream cannot yet end its sending side alone.
        if answered_last && connection.over_tcp && !connection.secure linger(connection.socket, stream);

        close(stream);
    }

    peer := stream.peer;
    write_error: Io.Io_Error;
    write_credit := config.data_rate_grace;

    limits: Limits;

    limits.max_line_size = config.max_line_size;
    limits.max_head_size = config.max_head_size;
    limits.max_headers = config.max_headers;
    limits.max_body_size = -1; // the route's limit is applied as the handler reads (see body.jai)

    // In the connection, not on the fiber's stack: the stack of a connection that stays open is
    // resident for as long as it is, and every 16 KiB page of it counts per connection.
    parser := *connection.parser;

    init(parser, .REQUEST, limits);

    defer free(parser);

    // The read buffer comes from the scheduler's pool. A connection whose reader can wait for
    // readability (a TCP stream) holds none while it is idle or waiting for more of a head, and
    // takes one only when bytes are there; any other connection keeps one for its whole life.
    buffers := read_buffers();
    buffer_size := max(config.read_buffer_size, 512);
    can_wait := Io.can_wait_readable(stream.reader);
    buffer: [] u8;

    defer if buffer.data give_buffer(buffers, buffer);

    if !can_wait buffer = take_buffer(buffers, buffer_size);

    out: [..] u8;
    body_buffer: [..] u8;

    defer array_reset(*out);
    defer array_reset(*body_buffer);

    pending: [] u8;
    served_here := 0;
    head_started: s64 = 0;

    // When the previous request began, and whether the client is sending them back to back.
    last_started: s64 = 0;
    hot := false;

    while true {
        // ---- The head of the next request.
        event: Event;

        while true {
            if pending.count == 0 {
                // About to wait for the client: it gets what it is owed first.
                if out.count > 0 {
                    write_error = paced_write(stream.writer, out, config.write_timeout, config.min_data_rate, config.data_rate_grace, *write_credit);

                    if write_error != .NONE return;

                    out.count = 0;

                    trim(*out, RETAIN_OUTPUT);
                }

                // One empty line before a request is let by (RFC 9112 2.2): some clients send one after a body. Anything
                // more, empty lines included, is the start of a request and runs against `header_timeout`.
                idle := idle(parser) && parser.skipped_lines <= 1;

                connection.idle = idle;

                timeout := config.idle_timeout;

                if !idle {
                    // The first bytes of this request came with the end of the previous one.
                    if head_started == 0 head_started = now_ms();

                    timeout = config.header_timeout;

                    if config.header_timeout > 0 {
                        timeout = head_started + config.header_timeout - now_ms();

                        if timeout <= 0 {
                            send_failure(server, stream, *out, http_error(408, "the request head was not received in time"));
                            answered_last = true;

                            return;
                        }
                    }
                }

                count: s64;
                error: Io.Io_Error;

                // Nothing is pending, so nothing points into the buffer.
                if can_wait && !hot && buffer.data {
                    give_buffer(buffers, buffer);
                    buffer = .[];
                }

                // A connection that is not busy also keeps none of its scratch memory (the
                // response buffer and the parser's storage grow again when it needs them).
                if can_wait && !hot {
                    trim(*out, 0);
                    trim(*body_buffer, 0);
                    trim(parser, 0);

                    // And none of the stack pages the last handler reached into.
                    if last_started != 0 Io.release_unused_stack();
                }

                if hot {
                    // A client that sent its last request a moment ago most likely sends the next
                    // one at once, and the read below completes without a second operation. It
                    // holds a buffer for that; if the client stays quiet for HOT_MS the buffer
                    // goes back and the wait continues without one.
                    if !buffer.data buffer = take_buffer(buffers, buffer_size);

                    limit := ifx timeout > 0 then min(timeout, HOT_MS) else HOT_MS;

                    Io.with_deadline(limit, #code {
                        count, error = Io.read(stream.reader, buffer);
                    });

                    if error == .TIMED_OUT && (timeout <= 0 || timeout > HOT_MS) {
                        give_buffer(buffers, buffer);
                        buffer = .[];

                        hot = false;
                        error = .NONE;

                        if timeout > 0 timeout -= HOT_MS;
                    }
                }

                if !hot && error == .NONE && count == 0 {
                    if can_wait {
                        Io.with_deadline(within(timeout), #code {
                            error = Io.wait_readable(stream.reader);
                        });

                        if error == .NONE {
                            buffer = take_buffer(buffers, buffer_size);

                            Io.with_deadline(within(timeout), #code {
                                count, error = Io.read(stream.reader, buffer);
                            });
                        }
                    } else {
                        Io.with_deadline(within(timeout), #code {
                            count, error = Io.read(stream.reader, buffer);
                        });
                    }
                }

                connection.idle = false;

                if error == .TIMED_OUT && !idle {
                    send_failure(server, stream, *out, http_error(408, "the request head was not received in time"));
                    answered_last = true;

                    return;
                }

                if error != .NONE || count == 0 return;

                if idle {
                    head_started = now_ms();

                    hot = can_wait && last_started != 0 && head_started - last_started < HOT_MS;
                }

                pending = .{ count, buffer.data };
            }

            used, next := parse(parser, pending);

            pending = advance(pending, used);

            if next.kind == .NEED_MORE continue;

            event = next;

            break;
        }

        if event.kind == .ERROR {
            send_failure(server, stream, *out, parse_failure(parser));
            answered_last = true;

            return;
        }

        if event.kind != .HEAD return;

        head := *parser.head;

        // ---- The request. The handler reads its body, if it wants it.
        started := now_ms();

        last_started = started;

        frame := *connection.frame;

        frame.* = .{};

        request := *frame.request;

        request.method = head.method;
        request.method_text = head.method_text;
        request.target = head.target;
        request.version = head.version;
        request.headers = head.headers;
        request.peer = peer;

        body := *frame.body;

        body.request = request;
        body.parser = parser;
        body.link = stream;
        body.buffer = buffer;
        body.pending = *pending;
        // What came with the head pays for its time as what is read later does.
        body.received = ifx head.body == .LENGTH then min(pending.count, head.content_length) else pending.count;
        body.out = *out;
        body.collected = *body_buffer;
        body.config = config;
        body.write_credit = *write_credit;
        body.limit = config.max_body_size;
        body.codings = head.codings;
        body.length = ifx head.body == .LENGTH then head.content_length else -1;
        body.body.content_length = body.length;
        body.continue_pending = head.expect_continue;

        body_buffer.count = 0;

        split_target(request);

        response := handle_request(app, request);

        if upgrade_connection(connection, stream, head, *response, pending, *out) return;

        // What the handler left of the body is read and dropped, or the connection closes.
        reusable := finish_body(body);

        if body.dead return;

        if response.source {
            problem: Http_Error;

            if !open_source(response.source, *problem) response = error_response(request, problem);
        }

        served_here += 1;
        server.served += 1;

        // A handler closes the connection by answering `Connection: close`.
        keep_alive := head.keep_alive && !server.stopping && reusable && !says_close(response.headers);

        if config.max_requests_per_connection > 0 && served_here >= config.max_requests_per_connection keep_alive = false;

        sent, kind := append_response(server, *out, *response, request, keep_alive);

        if !sent return;

        if config.log_requests {
            print("% % % (% ms)\n", request.method_text, request.target, response.status, now_ms() - started);
        }

        if response.source {
            if !send_source(server, stream, *out, response.source, kind == .CHUNKED, kind != .NONE) return;

            // No length to promise on HTTP/1.0: the end of the body is the end of the connection.
            if kind == .UNTIL_CLOSE keep_alive = false;
        }

        // A big body goes out from where it is instead of being copied after the head. Small
        // responses to pipelined requests are written together, but only up to what a connection
        // keeps: the write then waits for a client that is not reading.
        large := response.body.count >= LARGE_BODY && request.method != .HEAD && body_allowed(response.status);

        if large || out.count >= RETAIN_OUTPUT {
            write_error = paced_write(stream.writer, out, config.write_timeout, config.min_data_rate, config.data_rate_grace, *write_credit);

            if write_error != .NONE return;

            out.count = 0;

            trim(*out, RETAIN_OUTPUT);
        }

        if large {
            write_error = paced_write(stream.writer, response.body, config.write_timeout, config.min_data_rate, config.data_rate_grace, *write_credit);

            if write_error != .NONE return;
        }

        reset_temporary_storage();

        // One big request must not make the connection heavy for the rest of its life. The
        // response no longer points into the collected body.
        body_buffer.count = 0;
        trim(*body_buffer, RETAIN_OUTPUT);
        trim(parser, RETAIN_HEAD);

        if !keep_alive {
            write_error = paced_write(stream.writer, out, config.write_timeout, config.min_data_rate, config.data_rate_grace, *write_credit);

            answered_last = write_error == .NONE;

            return;
        }

        head_started = 0;
    }
}

LARGE_BODY :: 64 * 1024;

// How long, and for how many bytes, a connection being closed goes on reading what its client sends.
LINGER_MS :: 5000;
LINGER_BYTES :: 1024 * 1024;

// Ends the sending side, then reads and drops what the client still sends until it closes. Closing
// with bytes unread resets the connection, which can lose the response (RFC 9112 9.6).
linger :: no_inline (socket: Io.Tcp_Stream, stream: Link) {
    if Io.shutdown_write(socket) != .NONE return;

    buffer: [4096] u8;
    left := LINGER_BYTES;

    Io.with_deadline(LINGER_MS, #code {
        while left > 0 {
            count, error := Io.read(stream.reader, buffer);

            if error != .NONE || count == 0 break;

            left -= count;
        }
    });
}

// A connection whose last two requests began less than this many milliseconds apart keeps its read
// buffer while it waits for the next one, for at most this long. Waiting without a buffer costs a
// second operation per request (the readiness wait, then the read), which a client that is busy
// does not need.
HOT_MS :: 10;

// A connection keeps what it grew to between requests up to this much per array (a response
// buffer, the collected body, the parser's head storage); past it the memory is returned once the
// request is done, so one large request does not weigh on an idle connection.
RETAIN_OUTPUT :: 64 * 1024;
RETAIN_HEAD :: 16 * 1024;

// Frees `array` when it is empty and has grown past `limit` bytes.
trim :: (array: *[..] u8, limit: int) {
    if array.count == 0 && array.allocated > limit array_reset(array);
}

// Read buffers

// The free read buffers of one scheduler. A connection takes one when bytes are waiting for it and
// gives it back when it has nothing pending, so a server with many quiet connections needs about as
// many buffers as it has requests in flight, not connections.
Read_Buffers :: struct {
    size: int; // of the buffers in `free`
    free: [..] *u8;
    held: int; // taken and not yet given back
}

// Buffers kept for reuse per scheduler; more are freed as they come back.
READ_BUFFERS_KEPT :: 64;

read_buffers_key: s32;

read_buffers :: () -> *Read_Buffers {
    pool := cast(*Read_Buffers) Io.scheduler_local(*read_buffers_key);

    if pool return pool;

    pool = New(Read_Buffers);

    Io.set_scheduler_local(*read_buffers_key, pool, drop_read_buffers);

    return pool;
}

drop_read_buffers :: (value: *void) {
    pool := cast(*Read_Buffers) value;

    for pool.free free(it);

    array_reset(*pool.free);
    free(pool);
}

// A buffer of `size` bytes. Its contents are whatever the last user left.
take_buffer :: (pool: *Read_Buffers, size: int) -> [] u8 {
    pool.held += 1;

    // Servers with different `read_buffer_size`s on one scheduler: the pool follows the one that
    // finds it empty.
    if pool.free.count == 0 pool.size = size;

    if pool.size == size && pool.free.count > 0 {
        data := pool.free[pool.free.count - 1];
        pool.free.count -= 1;

        return .{ size, data };
    }

    return .{ size, alloc(size) };
}

give_buffer :: (pool: *Read_Buffers, buffer: [] u8) {
    pool.held -= 1;

    if buffer.count == pool.size && pool.free.count < READ_BUFFERS_KEPT {
        array_add(*pool.free, buffer.data);

        return;
    }

    free(buffer.data);
}

body_allowed :: (status: int) -> bool {
    return status >= HTTP_OK && status != HTTP_NO_CONTENT && status != HTTP_NOT_MODIFIED;
}

// Puts the head and body of `response` into `out`. A large body is left for the caller to send
// (the head only goes in); the caller checks `response.body.count >= LARGE_BODY`. A streamed
// response puts only its head; the caller sends the rest. Returns false when nothing can be
// sent, and how the body is framed.
append_response :: (server: *Server, out: *[..] u8, response: *Response, request: *Request, keep_alive: bool) -> bool, Body_Kind {
    options: Response_Options;

    options.version = request.version;
    options.request_method = request.method;
    options.keep_alive = keep_alive;
    options.date = http_date_now(*server.dates);
    options.server = server.app.config.server_name;

    mark := out.count;

    length := cast(s64) response.body.count;

    if response.source length = response.source.length;

    headers: [] Header_Field = response.headers;

    // A HEAD answer may state the length of the body a GET would send. The writer adds the
    // framing header itself, so the handler's one is taken out and its number used.
    if request.method == .HEAD && response.body.count == 0 && !response.source {
        stated, rest, found := stated_length(response.headers);

        if found {
            length = stated;
            headers = rest;
        }
    }

    kind, ok := write_response_head(out, response.status, headers, length, options);

    if !ok {
        // A handler built a response the writer refuses (a bad header, a status outside 100-599).
        out.count = mark;

        if response.source close_source(response.source);

        failure := internal_error("the handler produced an invalid response");
        replacement := problem_response(request, failure);

        kind, ok = write_response_head(out, 500, replacement.headers, replacement.body.count, options);

        if !ok return false, .NONE;

        response.* = replacement;
    }

    if kind == .LENGTH && response.body.count < LARGE_BODY {
        append_bytes(out, response.body.data, response.body.count);
    }

    return true, kind;
}

// Digits that always fit a `s64`.
MAX_LENGTH_DIGITS :: 18;

// The `Content-Length` a handler put in its headers: its number, the headers without it (in
// temporary storage), and whether it was a valid number.
stated_length :: (headers: [] Header_Field) -> s64, [] Header_Field, bool {
    for headers {
        if lookup_header_name(it.name) != .CONTENT_LENGTH continue;

        value := it.value;

        if value.count == 0 || value.count > MAX_LENGTH_DIGITS return 0, headers, false;

        number: s64;

        for value {
            if it < #char "0" || it > #char "9" return 0, headers, false;

            number = number * 10 + (it - #char "0");
        }

        rest: [..] Header_Field;
        rest.allocator = temp;

        for other: headers {
            if lookup_header_name(other.name) != .CONTENT_LENGTH array_add(*rest, other);
        }

        return number, rest, true;
    }

    return 0, headers, false;
}

// Fills in `path` and `query` from the target (an absolute-form target keeps only its path).
split_target :: (request: *Request) {
    target := request.target;

    // Only origin-form starts with "/", and `*` has nothing to split; a CONNECT never routes.
    scheme_end := find_index_from_left(target, "://");

    if scheme_end >= 0 && !begins_with(target, "/") {
        rest := slice(target, scheme_end + 3, target.count - scheme_end - 3);

        // The authority ends where the path or the query starts.
        end := 0;

        while end < rest.count && rest[end] != #char "/" && rest[end] != #char "?" end += 1;

        target = slice(rest, end, rest.count - end);
    }

    question := find_index_from_left(target, #char "?");

    if question >= 0 {
        request.path = slice(target, 0, question);
        request.query = slice(target, question + 1, target.count - question - 1);
    } else {
        request.path = target;
    }

    // An absolute-form target may name no path at all.
    if !request.path.count request.path = "/";
}

// The error response for a message the codec refused.
parse_failure :: (parser: *Parser) -> Http_Error {
    status := error_status(parser.error.kind);

    return http_error(status, parser.error.message);
}

// Sends an error and closes (the connection cannot be trusted to carry another request).
send_failure :: (server: *Server, stream: Link, out: *[..] u8, error: Http_Error) {
    frame := New(Request_Frame,, temp);

    frame.app = server.app;
    frame.request.version = .HTTP_1_1;

    request := *frame.request;

    response := error_response(request, error);

    append_response(server, out, *response, request, false);

    if response.body.count >= LARGE_BODY && body_allowed(response.status) append_bytes(out, response.body.data, response.body.count);

    Io.with_deadline(within(server.app.config.write_timeout), #code {
        Io.write(stream.writer, out.*);
    });

    out.count = 0;

    reset_temporary_storage();
}

// serve

Serve_State :: struct {
    app: *App;
    ok: s32 = 1;
    announced: s32;
    threads: int;
    address: string;
    error: Io.Io_Error; // why the first thread that failed could not listen
}

#scope_export

// Runs the app until it is stopped: SIGINT or SIGTERM (when `config.handle_signals`), or
// `shutdown(*app)` from another thread. One scheduler per `config.threads` (default: the
// processor count), each with its own listener on the same port. Returns once the servers have
// stopped; the error says why it could not start (the port is taken, two routes conflict, the TLS
// configuration is unusable) and is `.NONE` for a clean stop.
//
// ```jai,no_run,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     error := serve(*app); // returns after Ctrl-C
//     if error.kind != .NONE print("%\n", error_text(error));
// }
// ```
serve :: (app: *App) -> Serve_Error {
    invalid := check_app(app);

    if invalid.kind != .NONE return invalid;

    if app.config.handle_signals Io.catch_interrupts();

    state: Serve_State;

    state.app = app;
    state.threads = ifx app.config.threads > 0 then app.config.threads else Io.processor_count();

    Io.io_run_threads(state.threads, serve_thread, *state);

    if state.ok != 0 return .{};

    failure: Serve_Error;

    failure.kind = .CANNOT_LISTEN;
    failure.io_error = state.error;
    failure.message = tprint("cannot listen on %: %", app.config.address, state.error);

    return failure;
}

#scope_module

serve_thread :: (state: *Serve_State) {
    server, error := start_listening(state.app, state.threads > 1);

    if error.kind != .NONE {
        if compare_and_swap(*state.ok, 1, 0) state.error = error.io_error;

        return;
    }

    if compare_and_swap(*state.announced, 0, 1) {
        print("Http: listening on % (% thread%)\n", server_url(server), state.threads, ifx state.threads == 1 then "" else "s");
    }

    Io.add(*server.finished, 1);
    Io.spawn(watch, server);

    wait(server);
    close(*server);
}

// Polls for a reason to stop.
watch :: (server: *Server) {
    defer Io.done(*server.finished);
    app := server.app;

    while !server.stopping {
        if atomic_load(*app.shutdown_flag) != 0 || (app.config.handle_signals && Io.interrupted()) {
            stop(server);

            break;
        }

        Io.sleep(50);
    }
}
