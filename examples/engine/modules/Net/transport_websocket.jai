// WebSocket transport: the fallback when UDP is blocked and the only transport a browser has. Each message carries one
// packet. The transport itself delivers in order, but packets still carry sequence numbers, so everything above works
// the same.
//
// Natively every connection runs on `Extensions/Io` fibers (a reader and a writer), so the game loop must itself run
// inside `Io.io_run`; `poll` yields once per call when nothing is waiting so those fibers make progress. `send` never
// blocks: it queues the packet for the connection's writer.
//
// Server: `websocket_server()` makes the transport and an `Http.App` with the upgrade route `/net`. Set
// `websocket_app(t).config.tls` first for wss://, add your own routes to that app if you like, then call
// `websocket_serve` to listen. Client: `websocket_client()`; `connect` takes a `ws://` or `wss://` URL. Pass a custom
// `Http.Client` (TLS trust, in-process tests) to `websocket_client`.
//
// Browser (`OS == .WASM`): only the client exists (transport_websocket_wasm.jai), built on the browser client of
// `Extensions/WebSocket` (`Ws_Client`). The page must provide its host functions: merge the `functions` of
// `createWebSocketHost()` from `crates/jai-wasm/js/websocket_host.mjs` into the host given to the engine. Without them
// `connect` returns `NO_PEER`. The page delivers messages only while the program waits for it (for instance for the
// next frame), so the game loop must present or otherwise yield each frame.

// Makes a WebSocket server transport that upgrades requests to `/net` (so clients join `ws://host:port/net`). Nothing
// listens until `websocket_serve`.
websocket_server :: () -> *Transport {
    state := New(Ws_State);
    state.allocator = context.allocator;
    state.is_server = true;
    state.app.state = state;
    state.options.compression = false;
    Http.get(*state.app, "/net", ws_route);

    return ws_make_transport(state, "websocket-server");
}

// Starts accepting connections on `address` ("0.0.0.0:7777", port 0 picks one). Must run inside `Io.io_run`. Returns
// false when it cannot listen.
websocket_serve :: (t: *Transport, address: string) -> bool {
    state := cast(*Ws_State) t.data;
    if !Io.in_scheduler() || state.server return false;

    push_allocator(state.allocator);

    free(state.address.data);
    state.address = copy_string(address);
    state.app.config.address = state.address;

    server, error := Http.start(*state.app);
    if error.kind != .NONE return false;

    state.server = server;

    return true;
}

// The `Http.App` of a server transport, to set TLS or middleware before `websocket_serve`.
websocket_app :: (t: *Transport) -> *Http.App {
    return *(cast(*Ws_State) t.data).app;
}

// The URL a listening server transport is reachable at (for example "http://127.0.0.1:7777", join with ws://).
websocket_url :: (t: *Transport) -> string {
    state := cast(*Ws_State) t.data;
    if !state.server return "";
    return Http.server_url(state.server);
}

// Makes a listener for `net_host`: a WebSocket server on `bind_address:port`, or null when it cannot listen.
websocket_listener :: (bind_address: string, port: u16) -> *Transport {
    t := websocket_server();
    if !websocket_serve(t, tprint("%:%", bind_address, port)) {
        close(t);
        free(t);
        return null;
    }

    return t;
}

// Makes a client transport. `client` supplies TLS settings or an in-process test connection; null uses defaults.
websocket_client :: (client: *Http.Client = null) -> *Transport {
    state := New(Ws_State);
    state.allocator = context.allocator;
    state.options.client = client;
    state.options.compression = false;

    return ws_make_transport(state, "websocket-client");
}

#scope_file

Ws :: #import "Extensions/WebSocket";
Http :: #import "Extensions/Http";
Io :: #import "Extensions/Io";

Ws_Item :: struct {
    kind: Transport_Event_Kind;
    peer: Peer;
    data: [] u8;
}

Ws_Entry :: struct {
    state: *Ws_State;
    peer: Peer;
    out: *Io.Channel([] u8);
    connection: *Ws.Ws_Connection;
    url: string;
    closed: bool;
    writer_running: bool;
}

Ws_State :: struct {
    // Fibers run with their spawner's context; everything the transport owns uses this allocator.
    allocator: Allocator;
    is_server: bool;
    entries: [..] *Ws_Entry;
    inbox: [..] Ws_Item;
    inbox_head: s64;
    current: [] u8;
    fibers: s64;
    closing: bool;
    options: Ws.Ws_Options;

    app: Http.App;
    server: *Http.Server;
    address: string;
}

ws_make_transport :: (state: *Ws_State, name: string) -> *Transport {
    t := New(Transport);
    t.name = name;
    t.data = state;
    t.reliable = true;
    t.max_packet = 1200;
    t.send = ws_send;
    t.poll = ws_poll;
    t.connect = ws_connect;
    t.disconnect = ws_disconnect;
    t.close = ws_close;

    return t;
}

ws_entry :: (state: *Ws_State, peer: Peer) -> *Ws_Entry {
    if peer == NO_PEER || peer > cast(Peer) state.entries.count return null;
    return state.entries[peer - 1];
}

ws_new_entry :: (state: *Ws_State) -> *Ws_Entry {
    push_allocator(state.allocator);
    entry := New(Ws_Entry);
    entry.state = state;
    entry.peer = cast(Peer) state.entries.count + 1;
    entry.out = Io.make_channel([] u8, 512);
    array_add(*state.entries, entry);

    return entry;
}

ws_push :: (state: *Ws_State, kind: Transport_Event_Kind, peer: Peer, bytes: [] u8) {
    push_allocator(state.allocator);
    item: Ws_Item;
    item.kind = kind;
    item.peer = peer;

    if bytes.count {
        item.data.data = alloc(bytes.count);
        item.data.count = bytes.count;
        memcpy(item.data.data, bytes.data, bytes.count);
    }

    array_add(*state.inbox, item);
}

// The route that upgrades a request to a Net connection.
ws_route :: (request: *Http.Request) -> Http.Response {
    state := Http.app_state(request, Ws_State);
    return Ws.ws_upgrade(request, ws_serve, state, state.options);
}

// Runs on the fiber of an accepted connection until it ends.
ws_serve :: (connection: *Ws.Ws_Connection, state: *Ws_State) {
    if state.closing return;

    push_allocator(state.allocator);
    state.fibers += 1;
    entry := ws_new_entry(state);

    ws_run(state, entry, connection);
    state.fibers -= 1;
}

// Pumps one connection: spawns its writer, turns messages into inbox packets, reports the end.
ws_run :: (state: *Ws_State, entry: *Ws_Entry, connection: *Ws.Ws_Connection) {
    entry.connection = connection;
    entry.writer_running = true;
    state.fibers += 1;
    Io.spawn(ws_writer, entry);

    while !state.closing && !entry.closed {
        event := Ws.read(connection);
        if event.kind != .MESSAGE break;
        ws_push(state, .PACKET, entry.peer, event.data);
    }

    entry.closed = true;
    Io.close(entry.out);
    while entry.writer_running Io.yield();

    entry.connection = null;
    ws_push(state, .DISCONNECTED, entry.peer, .[]);
    state.fibers -= 1;
}

ws_writer :: (entry: *Ws_Entry) {
    push_allocator(entry.state.allocator);

    while true {
        data, error := Io.recv(entry.out);
        if error != .NONE break;
        if !entry.closed && entry.connection Ws.write(entry.connection, data, .BINARY);
        free(data.data);
    }

    entry.writer_running = false;
}

// A client's fiber: connects, then behaves like a server-side connection.
ws_client_fiber :: (pair: Ws_Pair) {
    state := pair.state;
    entry := pair.entry;

    push_allocator(state.allocator);
    state.fibers += 1;
    connection := New(Ws.Ws_Connection);
    value, error := Ws.ws_connect(entry.url, state.options);

    if error.kind == .NONE && !state.closing && !entry.closed {
        connection.* = value;
        ws_run(state, entry, connection);
        Ws.close(connection);
        Ws.free(connection);
    } else {
        entry.closed = true;
        Io.close(entry.out);
        ws_push(state, .DISCONNECTED, entry.peer, .[]);
    }

    free(connection);
    state.fibers -= 1;
}

Ws_Pair :: struct {
    state: *Ws_State;
    entry: *Ws_Entry;
}

ws_connect :: (t: *Transport, address: string) -> Peer {
    state := cast(*Ws_State) t.data;
    if state.is_server || !Io.in_scheduler() return NO_PEER;

    push_allocator(state.allocator);

    entry := ws_new_entry(state);
    entry.url = copy_string(address);
    Io.spawn(ws_client_fiber, Ws_Pair.{ state, entry });

    return entry.peer;
}

ws_disconnect :: (t: *Transport, peer: Peer) {
    state := cast(*Ws_State) t.data;
    entry := ws_entry(state, peer);

    if !entry || entry.closed return;

    entry.closed = true;
    Io.close(entry.out);
    if entry.connection Ws.abort(entry.connection);
}

ws_send :: (t: *Transport, peer: Peer, bytes: [] u8) {
    state := cast(*Ws_State) t.data;
    entry := ws_entry(state, peer);

    if !entry || entry.closed || bytes.count == 0 return;

    // The caller may be inside a temporary-storage scope.
    push_allocator(state.allocator);
    copy: [] u8;
    copy.data = alloc(bytes.count);
    copy.count = bytes.count;
    memcpy(copy.data, bytes.data, bytes.count);
    if !Io.try_send(entry.out, copy) free(copy.data);
}

ws_poll :: (t: *Transport, event: *Transport_Event) -> bool {
    state := cast(*Ws_State) t.data;

    if state.current.data {
        free(state.current.data);
        state.current = .[];
    }

    if state.inbox_head >= state.inbox.count {
        array_reset(*state.inbox);
        state.inbox_head = 0;
        // Let the connection fibers run once per poll, then look again.
        if Io.in_scheduler() && !state.closing Io.yield();
        if state.inbox.count == 0 return false;
    }

    item := state.inbox[state.inbox_head];

    state.inbox_head += 1;
    state.current = item.data;
    event.* = .{ kind = item.kind, peer = item.peer, data = item.data };

    return true;
}

ws_close :: (t: *Transport) {
    state := cast(*Ws_State) t.data;
    state.closing = true;

    for state.entries {
        it.closed = true;
        Io.close(it.out);
        if it.connection Ws.abort(it.connection);
    }

    if Io.in_scheduler() {
        if state.server Http.close(*state.server);

        spins := 0;
        while state.fibers > 0 && spins < 100000 {
            Io.yield();
            spins += 1;
        }
    }

    for state.entries {
        // A channel with a fiber still waiting on it must not be freed.
        if !it.writer_running {
            while true {
                data, found := Io.try_recv(it.out);
                if !found break;
                free(data.data);
            }

            Io.free(it.out);
        }

        free(it.url.data);
        free(it);
    }

    array_free(state.entries);
    for i: state.inbox_head..state.inbox.count - 1 free(state.inbox[i].data.data);

    array_free(state.inbox);
    free(state.current.data);
    free(state.address.data);
    Http.free(*state.app);
    free(state);
}
