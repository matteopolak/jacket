// Remote procedure calls: typed messages with a handler on the receiving side.

// Registers a handler for the RPC `name`. The message type `T` is any struct the codec can encode
// (the same rules as components). Register the same names on the server and the clients.
//
// ```jai,no_run
// Chat :: struct {
//     text: string;
// }
// rpc_register(net, "chat", Chat, (game: *Game, sender: u32, message: *Chat) {
//     log("client %: %", sender, message.text);
// });
// rpc_send(net, "chat", Chat.{ "hello" });
// ```
rpc_register :: (net: *Net, name: string, $T: Type, handler: (game: *Game, sender: u32, message: *T)) {
    entry: Rpc_Entry;
    entry.name = name;
    entry.id = cast(u32) (fnv_hash(name) & 0xFFFF_FFFF);
    entry.type = T;
    entry.codec = codec_for(T);
    entry.handler = cast(Rpc_Handler) handler;

    for net.rpcs assert(it.id != entry.id || it.name == name, "RPC names % and % collide", it.name, name);

    array_add(*net.rpcs, entry);
}

// Calls the RPC `name` somewhere else: `RPC_SERVER` (the default), `RPC_ALL` clients, or one client
// id. A server can also send to `RPC_SERVER` to call its own handler. Reliable calls arrive once
// and in order with other reliable messages; unreliable ones may be lost.
rpc_send :: (net: *Net, name: string, value: $T, target: u32 = RPC_SERVER, reliable := true) {
    entry: *Rpc_Entry;
    for *net.rpcs if it.name == name entry = it;

    assert(entry != null, "RPC % is not registered", name);

    payload: Byte_Writer;
    payload.data.allocator = temp;
    entity_map = .{ net, entity_to_wire, wire_to_entity };
    encode_struct(*payload, entry.codec, cast(*u8) *value);
    entity_map = .{};

    sender: u32 = net.client_id;

    if net.role == .SERVER && target == RPC_SERVER {
        dispatch_rpc(net, entry.id, 0, payload.data);
        return;
    }

    deliver_rpc(net, entry.id, sender, target, payload.data, reliable, 0);
}

#scope_module

// Queues an RPC envelope for the right connections.
deliver_rpc :: (net: *Net, id: u32, sender: u32, target: u32, payload: [] u8, reliable: bool, except: u32) {
    push_allocator(temp);
    envelope := Env.Rpc.{ id = id, sender = sender, target = target, payload = payload };
    bytes := pack_message(.RPC, envelope);

    queue :: (conn: *Conn, bytes: [] u8, reliable: bool, now: float64) {
        if reliable conn_send_reliable(conn, bytes, now);
        else conn_send_unreliable(conn, bytes);
    }

    if net.role == .CLIENT {
        queue(*net.conn, bytes, reliable, net.now);
        return;
    }

    for net.clients {
        if it.status != .CONNECTED || it.id == except continue;
        if target == RPC_ALL || target == it.id queue(*it.conn, bytes, reliable, net.now);
    }
}

// Handles an RPC message: dispatches it here, or (on the server) relays it to its target clients.
receive_rpc :: (net: *Net, from: u32, body: [] u8, reliable: bool) {
    push_allocator(temp);

    envelope, error := Proto.decode(Env.Rpc, body);
    if error.kind != .NONE return;

    if net.role == .CLIENT {
        dispatch_rpc(net, envelope.id, envelope.sender, envelope.payload);
        return;
    }

    // From a client. The server is the target, or it relays to others (never trusting the claimed sender).
    if envelope.target == RPC_SERVER {
        dispatch_rpc(net, envelope.id, from, envelope.payload);
    } else {
        deliver_rpc(net, envelope.id, from, envelope.target, envelope.payload, reliable, from);
    }
}

// Calls the handler registered for RPC `id` with the decoded payload.
dispatch_rpc :: (net: *Net, id: u32, sender: u32, payload: [] u8) {
    entry: *Rpc_Entry;
    for *net.rpcs if it.id == id entry = it;
    if !entry return;

    size := entry.codec.info.runtime_size;
    memory := alloc(max(size, 8),, temp);

    if entry.codec.info.initializer entry.codec.info.initializer(memory);
    else memset(memory, 0, size);

    entity_map = .{ net, entity_to_wire, wire_to_entity };
    ok := decode_struct(payload, entry.codec, memory);

    entity_map = .{};
    if !ok return;

    entry.handler(net.game, sender, memory);
}
