// Settings for [ws_upgrade] and [ws_connect]; `.{}` is what most callers want. `protocols` lists the
// subprotocols to offer or accept in preference order and must outlive the connection. Timeouts are
// in milliseconds; 0 or less means none.
//
// ```jai,skip_on(wasm)
// options := Ws_Options.{ protocols = .["chat"], read_timeout = 60_000 };
// assert(options.compression && options.limits.max_message_size == 64 << 20);
// ```
Ws_Options :: struct {
    limits: Ws_Limits;
    compression := true;
    protocols: [] string;

    // The client a connection is made through ([ws_connect] only): its base URL, TLS settings and
    // transport. Null makes a default one.
    client: *Http.Client;
    handshake_timeout: s64 = 30000;
    read_timeout: s64;
    write_timeout: s64 = 30000;
    close_timeout: s64 = 5000;
}

// Connection values must not be copied after first use. One reader and one writer may run concurrently.
Ws_Connection :: struct {
    options: Ws_Options;
    protocol: string;
    state: Connection_State; // the transport and buffers; leave it alone
}

// Runs a server connection after a successful [ws_upgrade]. The connection is borrowed until the
// handler returns, which closes it.
Ws_Handler :: #type (connection: *Ws_Connection);

// Checks a WebSocket upgrade request and returns the response for the route to send: `101` that
// then runs `handler` on the connection, or `400`/`426` for a bad request. It agrees on a
// subprotocol from `options.protocols` and on compression when `options.compression` is set. The
// handler borrows the connection until it returns; `options.protocols` must outlive it.
//
// ```jai,skip_on(wasm)
// #import "Basic";
// #import "Extensions/WebSocket";
// Http :: #import "Extensions/Http";
// Io :: #import "Extensions/Io";
//
// echo :: (connection: *Ws_Connection) {
//     event := read(connection);
//     if event.kind == .MESSAGE write(connection, event.data, event.opcode);
//     read(connection);
// }
//
// route :: (request: *Http.Request) -> Http.Response {
//     return ws_upgrade(request, echo);
// }
//
// main :: () {
//     Io.io_run(() {
//         app: Http.App;
//         Http.get(*app, "/", route);
//         connection, error := ws_connect("ws://localhost/", .{ client = Http.test_client(*app) });
//         assert(error.kind == .NONE);
//         assert(write(*connection, cast([] u8) "hello").kind == .NONE);
//         event := read(*connection);
//         assert(event.kind == .MESSAGE && cast(string) event.data == "hello");
//         assert(close(*connection, 1000, "done").kind == .NONE);
//         free(*connection);
//     });
// }
// ```
ws_upgrade :: (request: *Http.Request, handler: Ws_Handler, options := Ws_Options.{}) -> Http.Response {
    return upgrade_request(request, handler, null, null, options);
}

// [ws_upgrade] for a handler that works on state of yours: `data` is passed to it and must outlive
// the connection.
//
// ```jai,skip_on(wasm)
// #import "Basic";
// #import "Extensions/WebSocket";
// Http :: #import "Extensions/Http";
//
// Counter :: struct {
//     messages: int;
// }
//
// count :: (connection: *Ws_Connection, counter: *Counter) {
//     while read(connection).kind == .MESSAGE counter.messages += 1;
// }
//
// route :: (request: *Http.Request) -> Http.Response {
//     return ws_upgrade(request, count, Http.app_state(request, Counter));
// }
//
// main :: () {
//     counter: Counter;
//     app: Http.App;
//     app.state = *counter;
//     Http.get(*app, "/", route);
// }
// ```
ws_upgrade :: (request: *Http.Request, handler: (connection: *Ws_Connection, data: *$T), data: *T, options := Ws_Options.{}) -> Http.Response {
    return upgrade_request(request, null, cast(Data_Handler) handler, data, options);
}

#scope_module

Connection_State :: struct {
    codec: Ws_Codec;
    link: Http.Link;
    pending: [] u8;
    initial: [] u8;
    buffer: [16384] u8;
    write_lock: Io.Fiber_Mutex;
    dictionary: [..] u8;
    close_sent: bool;
    owned: bool;
    disposed: bool;
    freed: bool;
}

upgrade_request :: (request: *Http.Request, plain: Ws_Handler, typed: Data_Handler, data: *void, config: Ws_Options) -> Http.Response {
    key, key_ok, _ := unique_header(request.headers, "Sec-WebSocket-Key");
    version, version_ok, _ := unique_header(request.headers, "Sec-WebSocket-Version");

    if !version_ok || version != "13" return Http.with_header(Http.status_only(426), "Sec-WebSocket-Version", "13");
    if (!plain && !typed) || request.method != .GET || request.version != .HTTP_1_1 || !key_ok || key.count != 24 || !header_token(request.headers, "Upgrade", "websocket") || !header_token(request.headers, "Connection", "upgrade") return Http.text("invalid WebSocket handshake", 400);

    decoded, valid := Base64.base64_decode(key);

    defer if decoded.data free(decoded);
    if !valid || decoded.count != 16 return Http.text("invalid WebSocket key", 400);

    canonical := Base64.base64_encode(decoded);

    defer free(canonical);
    if canonical != key return Http.text("noncanonical WebSocket key", 400);

    selected: string;
    offered := joined_header(request.headers, "Sec-WebSocket-Protocol");

    if offered.count {
        rest := offered;
        while rest.count {
            _, item, after := cut(rest, #char ",");
            if !valid_token(trim(item, " \t")) return Http.text("invalid subprotocol offer", 400);
            rest = after;
        }

        for config.protocols {
            if !valid_token(it) return Http.text("invalid server subprotocol", 500);

            if protocol_offered(offered, it) {
                selected = it;
                break;
            }
        }
    }

    compression: Ws_Deflate;

    if config.compression {
        candidate, error := ws_negotiate(joined_header(request.headers, "Sec-WebSocket-Extensions"));
        // Declining an invalid/unsupported extension offer leaves the base protocol usable.
        if error.kind == .NONE compression = candidate;

        // The client's `client_no_context_takeover` only says it can reset its context for each
        // message (RFC 7692 7.1.1.2): agreeing would make it do so, for no gain to this server.
        compression.client_no_context_takeover = false;
    }

    state := New(Upgrade_State,, temp);
    state.* = .{ plain = plain, typed = typed, data = data, config = config, compression = compression, protocol = selected };
    response := Http.upgrade_response("websocket", serve_websocket, state);
    accept := ws_accept_key(key);

    response = Http.with_header(response, "Sec-WebSocket-Accept", copy_string(accept,, temp));
    free(accept);
    if selected.count response = Http.with_header(response, "Sec-WebSocket-Protocol", selected);
    if compression.enabled response = Http.with_header(response, "Sec-WebSocket-Extensions", extension_text(compression));

    return response;
}

#scope_export

// Opens a client connection to a `ws://` or `wss://` URL, using `options.client` (or a default
// `Http.Client`) for the transport and TLS. It must run on an Io fiber, and fails with
// `.TRANSPORT` otherwise; `.HANDSHAKE` means the server refused or answered wrongly. Release the
// connection with [close] or [free].
//
// ```jai,skip_on(wasm)
// #import "Basic";
// #import "Extensions/WebSocket";
// Http :: #import "Extensions/Http";
// Io :: #import "Extensions/Io";
//
// echo :: (connection: *Ws_Connection) {
//     event := read(connection);
//     if event.kind == .MESSAGE write(connection, event.data, event.opcode);
//     read(connection);
// }
//
// route :: (request: *Http.Request) -> Http.Response {
//     return ws_upgrade(request, echo);
// }
//
// main :: () {
//     Io.io_run(() {
//         app: Http.App;
//         Http.get(*app, "/", route);
//         connection, error := ws_connect("ws://localhost/", .{ client = Http.test_client(*app) });
//         assert(error.kind == .NONE);
//         assert(write(*connection, cast([] u8) "hello").kind == .NONE);
//         event := read(*connection);
//         assert(event.kind == .MESSAGE && cast(string) event.data == "hello");
//         assert(close(*connection, 1000, "done").kind == .NONE);
//         free(*connection);
//     });
// }
// ```
ws_connect :: (url: string, options := Ws_Options.{}) -> Ws_Connection, Ws_Error {
    config := options;
    client := options.client;

    if !Io.in_scheduler() return .{}, .{ .TRANSPORT, "ws_connect requires an Io fiber", 0 };

    http_url: string;
    if begins_with(url, "ws://") http_url = tprint("http://%", slice(url, 5, url.count - 5));
    else if begins_with(url, "wss://") http_url = tprint("https://%", slice(url, 6, url.count - 6));
    else return .{}, .{ .HANDSHAKE, "expected ws:// or wss:// URL", 0 };

    nonce: [16] u8;
    if !Crypto.random_bytes(nonce) return .{}, .{ .TRANSPORT, "secure randomness unavailable", 0 };

    key := Base64.base64_encode(string.{ 16, nonce.data });

    defer free(key);
    expected := ws_accept_key(key);

    defer free(expected);
    headers: [..] Http.Header_Field;

    defer array_free(headers);
    array_add(*headers, .{ name = "Connection", value = "Upgrade" });
    array_add(*headers, .{ name = "Upgrade", value = "websocket" });
    array_add(*headers, .{ name = "Sec-WebSocket-Key", value = key });
    array_add(*headers, .{ name = "Sec-WebSocket-Version", value = "13" });
    if config.compression array_add(*headers, .{ name = "Sec-WebSocket-Extensions", value = "permessage-deflate; client_max_window_bits; server_max_window_bits=15" });

    if config.protocols.count {
        builder: String_Builder;
        builder.allocator = temp;

        for config.protocols {
            if !valid_token(it) return .{}, .{ .HANDSHAKE, "invalid subprotocol", 0 };
            if it_index append(*builder, ", ");
            append(*builder, it);
        }

        array_add(*headers, .{ name = "Sec-WebSocket-Protocol", value = builder_to_string(*builder,, temp) });
    }

    local: Http.Client;
    if !client client = *local;

    upgrade: Http.Client_Upgrade;
    failure: Http.Client_Error;

    Io.with_deadline(budget(config.handshake_timeout), #code {
        upgrade, failure = Http.client_upgrade(client, http_url, headers);
    });
    defer Http.close(*upgrade);
    if failure.kind != .NONE return .{}, .{ ifx failure.kind == .TIMED_OUT then .TIMED_OUT else .HANDSHAKE, "HTTP upgrade failed", 0 };

    response := upgrade.response;

    accept, accept_ok, _ := unique_header(response.headers, "Sec-WebSocket-Accept");

    if !accept_ok || accept != expected || !header_token(response.headers, "Upgrade", "websocket") || !header_token(response.headers, "Connection", "upgrade") return .{}, .{ .HANDSHAKE, "invalid switching response", 0 };

    protocol, protocol_ok, protocol_present := unique_header(response.headers, "Sec-WebSocket-Protocol");
    if protocol_present && (!protocol_ok || !valid_token(protocol)) return .{}, .{ .HANDSHAKE, "invalid subprotocol selection", 0 };

    if protocol.count {
        allowed := false;
        for config.protocols if it == protocol allowed = true;
        if !allowed return .{}, .{ .HANDSHAKE, "unsolicited subprotocol", 0 };
    }

    extensions := joined_header(response.headers, "Sec-WebSocket-Extensions");
    compression, error := ws_negotiate(extensions, .CLIENT);

    if error.kind != .NONE return .{}, error;
    if compression.enabled && !config.compression return .{}, .{ .HANDSHAKE, "unsolicited compression", 0 };

    connection: Ws_Connection;
    connection.state.codec.role = .CLIENT;
    connection.state.codec.limits = config.limits;
    connection.state.codec.compression = compression;
    keep_buffers(*connection);
    connection.options = config;
    connection.protocol = copy_string(protocol);
    connection.state.link = upgrade.link;
    connection.state.initial = upgrade.pending;
    connection.state.pending = upgrade.pending;
    connection.state.owned = true;

    // The connection owns the link and the pending bytes now.
    upgrade.link = .{};
    upgrade.pending = .[];

    return connection, .{};
}

// Waits for the next message or close, answering pings and skipping pongs on the way. `event.data`
// is valid until the next read. After an `.ERROR` (including `options.read_timeout`) the connection
// is disposed. See [ws_connect] for an example.
read :: (connection: *Ws_Connection) -> Ws_Event {
    event: Ws_Event;

    if connection.state.disposed return .{ kind = .ERROR, error = .{ .CLOSED, "connection disposed", 0 } };

    Io.with_deadline(budget(connection.options.read_timeout), #code {
        event = read_event(connection);
    });
    if event.kind == .ERROR abort(connection);

    return event;
}

// Sends one text or binary message, split into frames of `limits.max_frame_size`, or a ping or
// pong. Text must be valid UTF-8 (`.UTF8`); a closing connection gives `.CLOSED`, and `.CLOSE` is
// refused: use [close]. A transport error or `write_timeout` disposes the connection. See
// [ws_connect] for an example.
write :: (connection: *Ws_Connection, data: [] u8, opcode := Ws_Opcode.TEXT) -> Ws_Error {
    if connection.state.disposed || connection.state.close_sent || connection.state.codec.state.closed return .{ .CLOSED, "connection is closing", 0 };
    if opcode != .TEXT && opcode != .BINARY && opcode != .PING && opcode != .PONG return .{ .PROTOCOL, "use close for close frames", 0 };
    if data.count > connection.options.limits.max_message_size return .{ .LIMIT, "message exceeds limit", 0 };

    if opcode == .TEXT {
        utf: Ws_Codec;
        for data if !utf_byte(*utf, it) return .{ .UTF8, "invalid outgoing text", it_index };
        if utf.state.utf_remaining return .{ .UTF8, "incomplete outgoing text", data.count };
    }

    result: Ws_Error;

    Io.with_deadline(budget(connection.options.write_timeout), #code {
        result = send_message(connection, data, opcode);
    });
    if result.kind == .TRANSPORT || result.kind == .TIMED_OUT abort(connection);

    return result;
}

// Sends close and waits for the peer under close_timeout, then closes the link. Release the buffers
// with [free].
// Do not call it while another fiber reads the connection. A reason over 123 bytes fails with
// `.PROTOCOL`. See [ws_connect] for an example.
close :: (connection: *Ws_Connection, code: u16 = 1000, reason: string = "") -> Ws_Error {
    if connection.state.disposed return .{};
    if reason.count > 123 return .{ .PROTOCOL, "close reason too long", 0 };

    payload: [125] u8;
    payload[0] = cast(u8) (code >> 8);
    payload[1] = cast,trunc(u8) code;
    if reason.count memcpy(payload.data + 2, reason.data, reason.count);

    data: [] u8 = .{ 2 + reason.count, payload.data };
    validation := check_close(data, 0);

    if validation.kind != .NONE return validation;

    result: Ws_Error;

    Io.with_grace(budget(connection.options.close_timeout), #code {
        if !connection.state.close_sent result = send_message(connection, data, .CLOSE);

        while result.kind == .NONE && !connection.state.codec.state.closed {
            event := read_event(connection);
            if event.kind == .ERROR result = event.error;
        }
    });
    abort(connection);

    return result;
}

// Drops the connection at once, without a close handshake: the link is closed and later reads and
// writes fail with `.CLOSED`. Calling it again does nothing. The buffers stay till [free].
//
// ```jai,skip_on(wasm)
// #import "Basic";
// #import "Extensions/WebSocket";
// Http :: #import "Extensions/Http";
// Io :: #import "Extensions/Io";
//
// route :: (request: *Http.Request) -> Http.Response {
//     return ws_upgrade(request, (connection: *Ws_Connection) {
//         read(connection);
//     });
// }
//
// main :: () {
//     Io.io_run(() {
//         app: Http.App;
//         Http.get(*app, "/", route);
//         connection, error := ws_connect("ws://localhost/", .{ client = Http.test_client(*app) });
//         assert(error.kind == .NONE);
//         defer free(*connection);
//         abort(*connection);
//         assert(write(*connection, cast([] u8) "late").kind == .CLOSED);
//     });
// }
// ```
abort :: (connection: *Ws_Connection) {
    if connection.state.disposed return;

    connection.state.disposed = true;

    if connection.state.owned {
        connection.state.owned = false;
        Http.close(connection.state.link);
    }
}

// Releases the connection's buffers. The connection must be closed first, with [close] or
// [abort]; freeing one whose link is still open asserts. Calling it again does nothing.
//
// ```jai,skip_on(wasm)
// connection: Ws_Connection;
// free(*connection);
// free(*connection);
// ```
free :: (connection: *Ws_Connection) {
    if connection.state.freed return;

    assert(!connection.state.owned, "free(*Ws_Connection) needs close or abort first");

    connection.state.disposed = true;
    connection.state.freed = true;

    free(*connection.state.codec);
    array_free(connection.state.dictionary);
    free(connection.state.initial.data);
    free(connection.protocol);
    connection.state.initial = .[];
    connection.state.pending = .[];
    connection.protocol = "";
}

#scope_module
Http :: #import "Extensions/Http";
Io :: #import "Extensions/Io";
Crypto :: #import,file "../../internal/crypto/random.jai";

Data_Handler :: #type (connection: *Ws_Connection, data: *void);

Upgrade_State :: struct {
    plain: Ws_Handler;
    typed: Data_Handler;
    data: *void;
    config: Ws_Options;
    compression: Ws_Deflate;
    protocol: string;
}

// The buffers grow during whichever read or write needs them to, under an allocator that may not last as long as the
// connection.
keep_buffers :: (connection: *Ws_Connection) {
    connection.state.dictionary.allocator = context.allocator;
    connection.state.codec.state.message.allocator = context.allocator;
    connection.state.codec.state.control.allocator = context.allocator;
    connection.state.codec.state.dictionary.allocator = context.allocator;
}

serve_websocket :: (link: Http.Link, pending: [] u8, data: *void) {
    state := cast(*Upgrade_State) data;
    connection: Ws_Connection;
    connection.state.link = link;
    connection.state.pending = pending;
    connection.options = state.config;
    connection.protocol = copy_string(state.protocol);
    connection.state.codec.limits = state.config.limits;
    connection.state.codec.compression = state.compression;
    keep_buffers(*connection);
    defer free(*connection);
    if state.typed state.typed(*connection, state.data);
    else state.plain(*connection);

    close(*connection);
}

budget :: (ms: s64) -> s64 {
    return ifx ms > 0 then ms else Io.NO_DEADLINE;
}

unique_header :: (headers: [] Http.Header_Field, name: string) -> string, bool, bool {
    value: string;
    count := 0;

    for headers if equal_nocase(it.name, name) {
        value = it.value;
        count += 1;
    }

    return value, count == 1, count != 0;
}

joined_header :: (headers: [] Http.Header_Field, name: string) -> string {
    builder: String_Builder;
    builder.allocator = temp;
    count := 0;

    for headers if equal_nocase(it.name, name) {
        if count append(*builder, ",");
        append(*builder, it.value);
        count += 1;
    }

    return builder_to_string(*builder,, temp);
}

header_token :: (headers: [] Http.Header_Field, name: string, token: string) -> bool {
    for headers if equal_nocase(it.name, name) && Http.has_token(it.value, token) return true;
    return false;
}

protocol_offered :: (offered: string, protocol: string) -> bool {
    rest := offered;
    while rest.count {
        _, item, after := cut(rest, #char ",");
        if trim(item, " \t") == protocol return true;
        rest = after;
    }

    return false;
}

transport_error :: (error: Io.Io_Error) -> Ws_Error {
    return .{ ifx error == .TIMED_OUT then .TIMED_OUT else .TRANSPORT, "WebSocket transport failed", 0 };
}

read_event :: (connection: *Ws_Connection) -> Ws_Event {
    while true {
        used, event := parse(*connection.state.codec, connection.state.pending);

        connection.state.pending = .{ connection.state.pending.count - used, connection.state.pending.data + used };

        if event.kind == .ERROR {
            code: u16 = 1002;
            if event.error.kind == .UTF8 code = 1007;
            if event.error.kind == .LIMIT || event.error.kind == .COMPRESSION code = 1009;

            payload := u8.[cast(u8) (code >> 8), cast,trunc(u8) code];

            if !connection.state.close_sent {
                Io.with_grace(budget(connection.options.close_timeout), #code {
                    send_message(connection, payload, .CLOSE);
                });
            }

            return event;
        }

        if event.kind == .MESSAGE return event;

        if event.kind == .CLOSE {
            if !connection.state.close_sent {
                failure := send_message(connection, event.data, .CLOSE);
                if failure.kind != .NONE return .{ kind = .ERROR, error = failure };
            }

            return event;
        }

        if event.kind == .PING {
            failure := send_message(connection, event.data, .PONG);
            // Nothing follows a close, ours included: a ping that crosses it goes unanswered.
            if failure.kind != .NONE && failure.kind != .CLOSED return .{ kind = .ERROR, error = failure };
        }

        if event.kind != .NEED_MORE continue;

        count, error := Io.read(connection.state.link.reader, connection.state.buffer);
        if error != .NONE return .{ kind = .ERROR, error = transport_error(error) };
        if count == 0 return .{ kind = .ERROR, error = .{ .TRANSPORT, "EOF without close frame", connection.state.codec.state.offset } };

        connection.state.pending = .{ count, connection.state.buffer.data };
    }

    return .{};
}

send_message :: (connection: *Ws_Connection, data: [] u8, opcode: Ws_Opcode) -> Ws_Error {
    result: Ws_Error;

    Io.with_deadline(budget(connection.options.write_timeout), #code {
        result = send_frames(connection, data, opcode);
    });

    return result;
}

send_frames :: (connection: *Ws_Connection, data: [] u8, opcode: Ws_Opcode) -> Ws_Error {
    error := Io.lock(*connection.state.write_lock);
    if error != .NONE return transport_error(error);

    defer Io.unlock(*connection.state.write_lock);
    if connection.state.close_sent return .{ .CLOSED, "close already sent", 0 };

    control := cast(u8) opcode >= 8;
    packed: [] u8;
    payload := data;
    compressed := connection.state.codec.compression.enabled && !control;

    if compressed {
        packed = ws_deflate(connection.state.codec.role, connection.state.codec.compression, data, connection.state.dictionary);
        payload = packed;
    }

    defer if packed.data free(packed.data);
    limit := connection.options.limits.max_frame_size;
    if limit <= 0 return .{ .LIMIT, "frame limit must be positive", 0 };

    out: [..] u8;

    defer array_free(out);
    at := 0;

    while true {
        count := ifx control then payload.count else min(limit, payload.count - at);
        final := at + count == payload.count;
        key: [4] u8;
        masked := connection.state.codec.role == .CLIENT;

        if masked && !Crypto.random_bytes(key) return .{ .TRANSPORT, "secure randomness unavailable", 0 };

        frame_error := ws_frame(*out, ifx at == 0 then opcode else .CONTINUATION, .{ count, payload.data + at }, .{ final = final, compressed = compressed && at == 0, masked = masked, key = key, limits = connection.options.limits });
        if frame_error.kind != .NONE return frame_error;

        _, failure := Io.write(connection.state.link.writer, out);
        if failure != .NONE return transport_error(failure);

        out.count = 0;
        at += count;
        if final break;
    }

    if compressed {
        settings := connection.state.codec.compression;
        no_context := ifx connection.state.codec.role == .CLIENT then settings.client_no_context_takeover else settings.server_no_context_takeover;
        bits := ifx connection.state.codec.role == .CLIENT then settings.client_max_window_bits else settings.server_max_window_bits;
        if !no_context retain_history(*connection.state.dictionary, data, bits);
    }

    if opcode == .CLOSE connection.state.close_sent = true;

    return .{};
}
