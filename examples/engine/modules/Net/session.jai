// Hosting, joining and the handshake.

// Starts a server in this game. Returns the `Net` that holds its state; the game's systems then
// accept clients, run their input, replicate entities and send snapshots every frame. Pass a
// ready transport in `config.transport`, or let it listen on `config.port` over UDP.
//
// ```jai,no_run
// game := create_game(.{ window = false });
// net := net_host(game, .{ port = 7777 });
// net_predict(net, move_player);
// ```
net_host :: (game: *Game, config := Net_Config.{}) -> *Net {
    net := new_net(game, .SERVER, config);

    if config.transport {
        net.transport = config.transport;
    } else {
        net.transport = make_listener(config);
        assert(net.transport != null, "could not listen on port %", config.port);
        net.owns_transport = true;
    }

    net.state = .CONNECTED;
    net.session = make_uuid(net);
    net.snapshot_interval = max(1, game.options.fixed_hz / max(config.snapshot_hz, 1));
    add_net_systems(game);

    return net;
}

// Joins the server at `address` (`host:port` for UDP, `ws://host:port/path` or `wss://...` for
// WebSocket, a listener name for loopback). The join completes over the next few frames: watch
// `net.state`, or set `config.on_connected`. A rejected client has `state == .REJECTED` and a
// `reject_reason`.
//
// ```jai,no_run
// net := net_join(game, "127.0.0.1:7777", .{ name = "ada" });
// ```
net_join :: (game: *Game, address: string, config := Net_Config.{}) -> *Net {
    net := new_net(game, .CLIENT, config);
    net.address = copy_string(address);

    if config.transport {
        net.transport = config.transport;
    } else {
        net.transport = make_client_transport(config, address);
        assert(net.transport != null, "could not open a connection to %", address);
        net.owns_transport = true;
    }

    net.server_peer = net.transport.connect(net.transport, address);
    start_connecting(net);

    if config.has_token {
        memcpy(net.token.bytes.data, config.token.data, 16);
        net.has_token = true;
    }

    add_net_systems(game);

    return net;
}

// Ends the session: tells the other side, releases the transport and detaches from the game.
net_close :: (net: *Net) {
    if !net return;

    if net.role == .SERVER {
        for net.clients {
            packet: [1] u8 = .[cast(u8) Packet_Kind.DISCONNECT];
            send(net.transport, it.peer, packet);
        }
    } else if net.state == .CONNECTED || net.state == .CONNECTING {
        packet: [1] u8 = .[cast(u8) Packet_Kind.DISCONNECT];
        send(net.transport, net.server_peer, packet);
    }

    for *net.game.services if it.name == "net" && it.data == net it.data = null;

    destroy_net(net);
}

// After a lost connection (state `.DISCONNECTED`), joins again with the token of the earlier
// session. The entities the server sent go, and come again once it answers. Within the server's grace period the client gets its entities back. `transport` replaces
// the old one (needed for loopback, where a dead endpoint cannot be reused); pass null to reuse it.
net_reconnect :: (net: *Net, transport: *Transport = null) {
    assert(net.role == .CLIENT, "only clients reconnect");

    if transport {
        if net.owns_transport {
            close(net.transport);
            free(net.transport);
            net.owns_transport = false;
        }

        net.transport = transport;
    }

    client_reset_world(net);
    conn_free(*net.conn);
    net.server_peer = net.transport.connect(net.transport, net.address);
    net.has_token = true;
    start_connecting(net);
}

// Sets the procedure that runs a player's input, on the server (the authority) and on the owning
// client (prediction).
net_predict :: (net: *Net, proc: Predict_Proc) {
    net.predict = proc;
}

// Sets the procedure that reads the local player's input once per fixed step. The default reads the
// game's `Input_State` actions, WASD and the mouse (see `default_input`).
net_input :: (net: *Net, proc: Input_Proc) {
    net.sample_input = proc;
}

// The Net attached to the game, or null.
net_of :: (game: *Game) -> *Net {
    return cast(*Net) find_service(game, "net");
}

// Whether this end is the server.
net_is_server :: inline (net: *Net) -> bool {
    return net.role == .SERVER;
}

// Whether a client is connected to its server (a server always is).
net_connected :: inline (net: *Net) -> bool {
    return net.state == .CONNECTED;
}

// The id the server gave this client (0 on a server or before joining).
net_client_id :: inline (net: *Net) -> u32 {
    return net.client_id;
}

// The reconnect token of this client's session. Keep it to rejoin after a dropped connection.
net_token :: inline (net: *Net) -> [16] u8 {
    return net.token.bytes;
}

// The client's connection statistics (rtt, loss, bytes), for the network panel.
net_stats :: inline (net: *Net) -> *Net_Stats {
    return *net.conn.stats;
}

// A connected client's statistics, from the server's side; null for an unknown id.
net_client_stats :: (net: *Net, client: u32) -> *Net_Stats {
    c := find_client(net, client);
    if !c return null;
    return *c.conn.stats;
}

// Ids of the clients the server knows (connected or waiting for a reconnect).
net_clients :: (net: *Net) -> [] u32 {
    ids: [..] u32;
    ids.allocator = temp;
    for net.clients array_add(*ids, it.id);
    return ids;
}

// The entity a client owns first, or no entity.
net_entity_of :: (net: *Net, client: u32) -> Entity {
    result := NO_ENTITY;

    for view: query(*net.game.world, .[Networked]) {
        list := entities(view);
        for column(view, Networked) if it.owner == client && result == NO_ENTITY result = list[it_index];
    }

    return result;
}

// The server-side id of a replicated entity (0 if it has none yet).
net_id_of :: (game: *Game, e: Entity) -> u32 {
    networked := get(*game.world, e, Networked);
    if !networked return 0;
    return networked.id;
}

// A short text table of every connection's statistics (round trip, jitter, loss, traffic), one line per connection:
// the server lists its clients, a client lists itself. The editor's network panel shows these numbers; this is the same
// for logs. The string is in temporary storage.
net_report :: (net: *Net) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    if net.role == .CLIENT {
        report_line(*builder, "server", net.state == .CONNECTED, net_stats(net));
    } else {
        for net.clients report_line(*builder, tprint("%:%", it.id, it.name), it.status == .CONNECTED, *it.conn.stats);
    }

    return builder_to_string(*builder,, temp);
}

#scope_module

// Begins a new attempt to join. Its number is the wall clock's, so that a program started again also gets a larger one
// than it had before; within a program it always goes up.
start_connecting :: (net: *Net) {
    net.attempt = max(net.attempt + 1, cast(u64) max(lobby_now_ms(), 0));
    net.state = .CONNECTING;
    net.connect_started = net.game.time.real_time;
    net.last_connect_attempt = -1000;
}

// Allocates a `Net` and attaches it to the game.
new_net :: (game: *Game, role: Net_Role, config: Net_Config) -> *Net {
    net := New(Net);
    net.game = game;
    net.role = role;
    net.config = config;

    // The caller's strings may be temporary, and these are read as long as the net runs.
    net.config.name = intern(config.name);
    net.config.session_name = intern(config.session_name);
    net.config.map = intern(config.map);

    if config.seed {
        net.rng.state = config.seed * 2654435761 + 1;
    } else {
        random := uuid_v4();
        memcpy(*net.rng.state, random.bytes.data, 8);
        net.rng.state |= 1;
    }

    net.sample_input = default_input;
    net.snapshot_interval = max(1, game.options.fixed_hz / max(config.snapshot_hz, 1));

    build_schema(*net.schema, *net.config);
    net.transform_index = schema_index(*net.schema, component_id(Transform));
    net.schema_registry_count = component_registry.count;
    add_service(game, "net", net, (game: *Game, data: *void) {
        if data destroy_net(cast(*Net) data);
    });

    return net;
}

// Frees a `Net` and everything it owns.
destroy_net :: (net: *Net) {
    if net.role == .SERVER {
        for net.clients free_client(it);
        array_free(net.clients);
    } else {
        conn_free(*net.conn);
        for *net.remote free_client_entity(it);

        array_free(net.remote);
        for *net.predicted array_free(it.data);

        array_free(net.predicted);
        array_free(net.local_commands);
    }

    array_free(net.rpcs);
    array_free(net.entities);
    array_free(net.free_slots);
    array_free(net.always_relevant);
    free_grid(*net.grid);
    array_free(net.schema.components);
    array_free(net.writer.data);
    array_free(net.entity_writer.data);
    if net.address.count free(net.address.data);
    if net.reject_reason.count free(net.reject_reason.data);

    if net.owns_transport {
        close(net.transport);
        free(net.transport);
    }

    free(net);
}

// Components are registered the first time they are used, so one may appear after hosting. While
// nobody is connected the schema can still change: rebuild it when the registry grew.
refresh_schema :: (net: *Net) {
    if net.schema_registry_count == component_registry.count return;

    busy := ifx net.role == .SERVER then net.clients.count > 0 else net.state == .CONNECTED;
    if busy return;

    net.schema_registry_count = component_registry.count;
    build_schema(*net.schema, *net.config);
    net.transform_index = schema_index(*net.schema, component_id(Transform));
}

// Registers the systems that drive networking (once per game).
add_net_systems :: (game: *Game) {
    // Order matters: smoothing is removed before anything simulates, then packets are read and
    // reconciled, then the fixed step runs the player's input.
    add_system(game, "net undo smoothing", .PRE_UPDATE, net_undo_smoothing, -200);
    add_system(game, "net receive", .PRE_UPDATE, net_receive, -100);
    add_system(game, "net fixed", .FIXED_UPDATE, net_fixed, -100);
    add_system(game, "net interpolate", .UPDATE, net_interpolate, 1000);
    add_system(game, "net send", .POST_UPDATE, net_send, 1000);
}

// System: removes the previous frame's smoothing offset.
net_undo_smoothing :: (game: *Game) {
    net := net_of(game);
    if net && net.role == .CLIENT client_undo_smoothing(net);
}

// System: reads the transport at the start of the frame.
net_receive :: (game: *Game) {
    net := net_of(game);
    if !net return;

    refresh_schema(net);

    net.now = game.time.real_time;
    if net.role == .SERVER server_receive(net);
    else client_receive(net);
}

// System: the network part of each fixed step.
net_fixed :: (game: *Game) {
    net := net_of(game);
    if !net return;

    if net.role == .SERVER server_fixed(net);
    else client_fixed(net);
}

// System: places remote entities and applies the smoothing offset.
net_interpolate :: (game: *Game) {
    net := net_of(game);
    if net && net.role == .CLIENT client_update(net);
}

// System: sends this frame's packets at the end of the frame.
net_send :: (game: *Game) {
    net := net_of(game);
    if !net return;

    net.now = game.time.real_time;
    if net.role == .SERVER server_send(net);
    else client_send(net);
}

// A random 128-bit id (version 4 layout). Repeatable when the config has a seed.
make_uuid :: (net: *Net) -> Uuid {
    if !net.config.seed {
        id, error := uuid_v4();
        if error.kind == .NONE return id;
    }

    id: Uuid;

    for 0..3 {
        word := next_u32(*net.rng);
        memcpy(id.bytes.data + it * 4, *word, 4);
    }

    id.bytes[6] = (id.bytes[6] & 0x0F) | 0x40;
    id.bytes[8] = (id.bytes[8] & 0x3F) | 0x80;

    return id;
}

// [kind][protobuf of value], in temporary storage.
pack_message :: (kind: Message_Kind, value: $T) -> [] u8 {
    push_allocator(temp);
    bytes := Proto.encode(value);

    result: [..] u8;
    result.allocator = temp;
    array_add(*result, cast(u8) kind);
    for bytes array_add(*result, it);

    return result;
}

// [packet kind][protobuf of value], in temporary storage.
pack_packet :: (kind: Packet_Kind, value: $T) -> [] u8 {
    push_allocator(temp);
    bytes := Proto.encode(value);

    result: [..] u8;
    result.allocator = temp;
    array_add(*result, cast(u8) kind);
    for bytes array_add(*result, it);

    return result;
}

// Wire descriptions of our components for a Hello or Welcome.
component_descs :: (net: *Net) -> [..] Env.Component_Desc {
    return describe_schema(*net.schema);
}

Welcome_Check :: struct {
    ok: bool;
    reason: string;
}

// The input hook used when none is given: WASD as `move`, and each of the game's input actions (up to 32) as a bit.
default_input :: (game: *Game, command: *Input_Command) {
    input := *game.input;
    move := wasd(input);

    command.move = move;

    for input.actions {
        if it_index < 32 && action_down(input, it.name) command.actions |= cast(u32) 1 << cast(u32) it_index;
    }
}

report_line :: (builder: *String_Builder, name: string, connected: bool, stats: *Net_Stats) {
    print_to_builder(builder, "% % rtt % ms jitter % ms loss % % out % B in % B resends %\n", name,
                     ifx connected then "up" else "down", cast(s32) (stats.rtt * 1000), cast(s32) (stats.jitter * 1000),
                     cast(s32) (stats.loss * 100), "pct", stats.bytes_out, stats.bytes_in, stats.resends);
}
