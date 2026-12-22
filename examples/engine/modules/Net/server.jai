// The server: accepting clients, running their input and replicating entities to them.

#scope_module

// The tick the next snapshot describes. Starts at 1 so that 0 can mean "none".
net_tick :: inline (net: *Net) -> u32 {
    return cast(u32) net.game.time.tick + 1;
}

// The server's record for a client id, or null.
find_client :: (net: *Net, id: u32) -> *Net_Client {
    for net.clients if it.id == id return it;
    return null;
}

// The server's record for a transport peer, or null.
client_of_peer :: (net: *Net, peer: Peer) -> *Net_Client {
    for net.clients if it.peer == peer return it;
    return null;
}

// The server's record for the client that was given this reconnect token, or null.
client_of_token :: (net: *Net, token: [] u8) -> *Net_Client {
    if token.count != 16 return null;
    for net.clients if memcmp(it.token.bytes.data, token.data, 16) == 0 return it;

    return null;
}

// Releases a client record and everything queued for it.
free_client :: (client: *Net_Client) {
    conn_free(*client.conn);
    array_free(client.commands.list);

    for *client.known array_free(it.baseline.data);

    array_free(client.known);

    array_free(client.unconfirmed);

    for *client.pending {
        array_free(it.entries);
        array_free(it.bytes);
    }

    if client.name.count free(client.name.data);

    free(client);
}

// Drains the transport on the server and drops clients that have timed out.
server_receive :: (net: *Net) {
    event: Transport_Event;

    while poll(net.transport, *event) {
        if event.kind == .PACKET {
            count(.NET_BYTES_RECEIVED, event.data.count);
            server_handle_packet(net, event.peer, event.data);
        } else if event.kind == .DISCONNECTED {
            client := client_of_peer(net, event.peer);
            if client && client.status == .CONNECTED {
                client.status = .LOST;
                client.lost_at = net.now;
            }
        }
    }

    config := *net.config;
    index := 0;

    while index < net.clients.count {
        client := net.clients[index];

        if client.status == .CONNECTED && net.now - client.last_seen > config.timeout {
            client.status = .LOST;
            client.lost_at = net.now;
        }

        if client.status == .LOST && net.now - client.lost_at > config.reconnect_grace {
            remove_client(net, client);
            continue;
        }

        index += 1;
    }
}

// Drops a client for good: its entities go, and so does its slot.
remove_client :: (net: *Net, client: *Net_Client) {
    owned: [..] Entity;
    owned.allocator = temp;

    for view: query(*net.game.world, .[Networked]) {
        list := entities(view);
        for column(view, Networked) if it.owner == client.id array_add(*owned, list[it_index]);
    }

    for owned despawn(*net.game.world, it);

    id := client.id;

    for net.clients if it == client {
        array_unordered_remove_by_index(*net.clients, it_index);
        break;
    }

    free_client(client);
    if net.config.on_client_disconnected net.config.on_client_disconnected(net, id);
}

// Routes one datagram: connect requests to the handshake, others to the client's channel.
server_handle_packet :: (net: *Net, peer: Peer, data: [] u8) {
    if !data.count return;

    kind := cast(Packet_Kind) (data[0] & 0x7F);

    if kind == {
        case .CONNECT;
            handle_connect(net, peer, bytes_view(data, 1, data.count - 1));
        case .DATA;
            client := client_of_peer(net, peer);

            if !client {
                // Someone we do not know (we restarted, or forgot them): tell them.
                reply: [1] u8 = .[cast(u8) Packet_Kind.DISCONNECT];
                send(net.transport, peer, reply);
                return;
            }

            if client.status == .LOST client.status = .CONNECTED;

            client.last_seen = net.now;

            if conn_receive(*client.conn, net.now, data) server_process_messages(net, client);

            clear_inbox(*client.conn);
        case .DISCONNECT;
            client := client_of_peer(net, peer);
            if client remove_client(net, client);
        case; // server-to-client kinds and unknown bytes are ignored
    }
}

// The server side of the handshake: checks version and schema, resumes or creates the client.
handle_connect :: (net: *Net, peer: Peer, body: [] u8) {
    // Only the message itself is temporary: the client made here, and what the game's callback allocates, live on.
    hello, error := Proto.decode(Env.Hello, body,, temp);
    if error.kind != .NONE return;

    reject :: (net: *Net, peer: Peer, reason: string) {
        bytes := pack_packet(.REJECT, Env.Reject.{ reason = reason });
        send(net.transport, peer, bytes);
    }

    if hello.protocol != PROTOCOL_VERSION {
        reject(net, peer, tprint("protocol version % (server speaks %)", hello.protocol, PROTOCOL_VERSION));
        return;
    }

    if hello.schema_hash != net.schema.hash {
        why := compare_schema(*net.schema, hello.components);
        reject(net, peer, ifx why.count then why else "replicated components differ");
        return;
    }

    client := client_of_peer(net, peer);
    resumed := false;

    if client && hello.attempt == client.attempt {
        // A repeated CONNECT from a client we already accepted: answer again.
        resumed = client.resumed_flag;
    } else {
        // A new attempt to join; the token says whose. One older than what we accepted was held up on the way.
        returning := client_of_token(net, hello.token);

        if client && hello.attempt < client.attempt return;
        if returning && hello.attempt < returning.attempt return;

        // Someone else is at this address now, so whoever was there is gone.
        if client && client != returning remove_client(net, client);

        client = returning;

        if client {
            // The same player again: start the streams afresh and send the world again.
            resumed = true;
            client.peer = peer;
            client.attempt = hello.attempt;
            reset_client_streams(net, client);
        }
    }

    if !client {
        if net.clients.count >= net.config.max_clients {
            reject(net, peer, "server full");
            return;
        }

        client = New(Net_Client);
        client.id = net.next_client_id;
        net.next_client_id += 1;
        client.peer = peer;
        client.attempt = hello.attempt;
        client.token = make_uuid(net);
        client.session = net.session;
        client.name = copy_string(hello.name);
        conn_init(*client.conn, net.config.mtu);
        array_add(*net.clients, client);
        client.new_client = true;
    }

    client.resumed_flag = resumed;
    client.status = .CONNECTED;
    client.last_seen = net.now;

    welcome := Env.Welcome.{
        client_id = client.id,
        session_id = "",
        tick_rate = cast(u32) net.game.options.fixed_hz,
        snapshot_hz = cast(u32) net.config.snapshot_hz,
        server_tick = net_tick(net),
        resumed = resumed,
        server_time = net.game.time.time,
        attempt = client.attempt,
    };

    welcome.token = .{ 16, client.token.bytes.data };
    welcome.components = component_descs(net);
    sid := format_uuid(net.session,, temp);

    welcome.session_id = sid;

    bytes := pack_packet(.ACCEPT, welcome);

    send(net.transport, peer, bytes);

    if client.new_client {
        client.new_client = false;
        if net.config.on_client_connected net.config.on_client_connected(net, client.id);
    }
}

// Starts a returning client's streams over: new connection state, nothing known, no commands.
reset_client_streams :: (net: *Net, client: *Net_Client) {
    conn_free(*client.conn);
    conn_init(*client.conn, net.config.mtu);

    for *client.known {
        it.net_id = 0;
        it.baseline.tick = 0;
        it.baseline.mask = 0;
    }

    for *client.pending it.sequence = 0;

    client.unconfirmed.count = 0;
    client.commands.list.count = 0;
    client.commands.started = false;
    client.commands.last_processed = 0;
}

// Dispatches the messages a client's channel delivered.
server_process_messages :: (net: *Net, client: *Net_Client) {
    for m: client.conn.inbox {
        bytes := message_bytes(*client.conn, m);
        if !bytes.count continue;

        kind := cast(Message_Kind) bytes[0];
        body := bytes_view(bytes, 1, bytes.count - 1);

        if kind == {
            case .INPUT; receive_input(net, client, body);
            case .RPC; receive_rpc(net, client.id, body, m.reliable);
            case; // server-to-client kinds and unknown bytes are ignored
        }
    }
}

// Queues a client's input commands (ignoring ones already seen) and its snapshot acknowledgement.
receive_input :: (net: *Net, client: *Net_Client, body: [] u8) {
    batch, error := Proto.decode(Env.Input_Batch, body,, temp);
    if error.kind != .NONE return;

    queue := *client.commands;

    for batch.commands {
        if it.tick <= queue.last_processed continue;

        command := Input_Command.{ tick = it.tick, actions = it.actions };
        command.move = .{ it.move_x, it.move_y };
        command.look = .{ it.look_yaw, it.look_pitch };
        for it.axes if it_index < 2 command.axes[it_index] = it;

        // Insert in tick order, ignoring ones we already hold.
        index := queue.list.count;
        duplicate := false;

        while index > 0 && queue.list[index - 1].tick >= command.tick {
            if queue.list[index - 1].tick == command.tick duplicate = true;
            index -= 1;
        }

        if !duplicate array_insert_at(*queue.list, command, index);
    }

    process_snapshot_acks(net, client, batch.ack_snapshot, batch.ack_bits);
}

// The snapshots the client says it has seen become the baseline new deltas are made against.
process_snapshot_acks :: (net: *Net, client: *Net_Client, newest: u32, bits: u32) {
    if newest == 0 return;

    promote_snapshot(net, client, newest);

    for 0..31 {
        if bits & (cast(u32) 1 << cast(u32) it) && newest > cast(u32) it + 1 {
            promote_snapshot(net, client, newest - cast(u32) it - 1);
        }
    }
}

// Makes an acknowledged snapshot the delta baseline for the entities it carried.
promote_snapshot :: (net: *Net, client: *Net_Client, sequence: u32) {
    pending := *client.pending[sequence % SNAPSHOT_HISTORY];
    if pending.sequence != sequence return;

    for entry: pending.entries {
        if entry.slot >= cast(u32) client.known.count continue;

        known := *client.known[entry.slot];
        if known.net_id != entry.net_id || known.baseline.tick >= pending.tick continue;
        if !known.confirmed || sequence <= known.confirmed_after continue;

        array_resize(*known.baseline.data, net.schema.state_size, initialize = false);
        memcpy(known.baseline.data.data, pending.bytes.data + entry.offset, net.schema.state_size);
        known.baseline.mask = entry.mask;
        known.baseline.tick = pending.tick;
    }

    for entry: pending.entries {
        if entry.slot >= cast(u32) client.known.count continue;

        known := *client.known[entry.slot];
        if known.net_id == entry.net_id && known.confirmed && sequence > known.confirmed_after {
            known.acked_sequence = max(known.acked_sequence, sequence);
        }
    }

    pending.sequence = 0;
}

// The next command to run for a client this fixed step, if any.
next_command :: (net: *Net, client: *Net_Client) -> Input_Command, bool {
    queue := *client.commands;

    if !queue.started {
        if queue.list.count < net.config.input_buffer return .{}, false;
        queue.started = true;
    }

    if queue.list.count {
        first := queue.list[0];
        behind := queue.list.count > net.config.input_buffer + 3;

        if queue.last_processed == 0 || first.tick == queue.last_processed + 1 || behind {
            array_ordered_remove_by_index(*queue.list, 0);
            queue.last_processed = first.tick;
            queue.last_command = first;
            return first, true;
        }
    }

    // Nothing usable arrived in time: keep doing what the player was doing.
    queue.starved += 1;

    return queue.last_command, queue.last_command.tick != 0;
}

// The server's fixed step: runs `predict` on each owned entity with its next queued command.
server_fixed :: (net: *Net) {
    assign_net_ids(net);

    owned: [..] Owned_Entity;
    owned.allocator = temp;

    for view: query(*net.game.world, .[Networked]) {
        list := entities(view);
        for column(view, Networked) if it.owner != 0 array_add(*owned, .{ it.owner, list[it_index] });
    }

    for client: net.clients {
        command, ok := next_command(net, client);
        if !ok || !net.predict continue;

        for owned if it.client == client.id net.predict(net.game, it.entity, *command);
    }
}

Owned_Entity :: struct {
    client: u32;
    entity: Entity;
}

// Whether network id `id` is the one the entity table gave to `e`. Copying an entity copies its component, and one
// loaded or added by the game may hold any number, so the id in the component alone says nothing.
is_net_id_of :: (net: *Net, id: u32, e: Entity) -> bool {
    slot := id_slot(id);
    if slot >= cast(u32) net.entities.count return false;

    entry := net.entities[slot];
    return entry.id == id && entry.entity == e;
}

// Gives every `Networked` entity that has no id of its own one, and files it in the entity table.
assign_net_ids :: (net: *Net) {
    world := *net.game.world;

    for view: query(world, .[Networked]) {
        list := entities(view);

        for *column(view, Networked) {
            if it.id != 0 && is_net_id_of(net, it.id, list[it_index]) continue;

            slot: u32;

            if net.free_slots.count {
                slot = pop(*net.free_slots);
            } else {
                slot = cast(u32) net.entities.count;
                array_add(*net.entities, .{});
            }

            entry := *net.entities[slot];

            it.id = ((entry.generation & 0xFFF) << 20) | (slot + 1);
            entry.id = it.id;
            entry.entity = list[it_index];
        }
    }
}

// What `id_slot` gives for an id that has none.
NO_SLOT: u32 : 0xFFFF_FFFF;

// The entity table slot in a network id: the low 20 bits, which count from 1.
id_slot :: inline (id: u32) -> u32 {
    return (id & 0xF_FFFF) - 1;
}

// Refreshes what the table knows of each entity (owner, position, relevance class) and frees the
// slots of entities that are gone.
refresh_entities :: (net: *Net) {
    world := *net.game.world;

    for *net.entities {
        if it.id == 0 continue;

        networked := get(world, it.entity, Networked);

        if !networked || networked.id != it.id {
            it.id = 0;
            it.generation += 1;
            array_add(*net.free_slots, cast(u32) it_index);
            continue;
        }

        it.owner = networked.owner;
        transform := get(world, it.entity, Transform);

        it.has_position = transform != null;
        if transform it.position = transform.position;

        it.always = !it.has_position || has(world, it.entity, Always_Relevant);
    }
}

// Sends spawns, despawns and snapshots to every client on the snapshot interval.
server_send :: (net: *Net) {
    assign_net_ids(net);
    tick := cast(s64) net.game.time.tick;
    before := total_bytes_out(net);

    if net.clients.count && tick - net.last_snapshot_tick >= net.snapshot_interval {
        net.last_snapshot_tick = tick;
        refresh_entities(net);
        build_grid(net);

        for net.clients if it.status == .CONNECTED send_snapshot(net, it);
    }

    for net.clients {
        if it.status != .CONNECTED continue;
        conn_flush(*it.conn, net.now, net.transport, it.peer, 0, net.config.keepalive);
    }

    count(.NET_BYTES_SENT, total_bytes_out(net) - before);
}

// Bytes all clients were sent so far.
total_bytes_out :: (net: *Net) -> s64 {
    total: s64;
    for net.clients total += it.conn.stats.bytes_out;
    return total;
}

Candidate :: struct {
    slot: u32;
    priority: float;
    owned: bool;
}

// How often an entity at distance `d` is updated, as a fraction of snapshots.
update_rate :: (config: *Net_Config, d: float) -> float {
    if d <= config.near_radius return 1;
    span := max(config.relevance_radius - config.near_radius, 0.001);
    t := clamp((d - config.near_radius) / span, 0, 1);
    return 1 + (config.min_update_rate - 1) * t;
}

// Builds and sends one client's snapshot within its bandwidth budget.
send_snapshot :: (net: *Net, client: *Net_Client) {
    world := *net.game.world;
    config := *net.config;
    tick := net_tick(net);
    schema := *net.schema;

    if client.known.count < net.entities.count array_resize(*client.known, net.entities.count);

    // Learn which spawns have arrived: snapshots sent from now on can be trusted as baselines.
    for id: take_acked_reliable(*client.conn) {
        for spawn: client.unconfirmed {
            if spawn.message != id continue;

            if spawn.slot < cast(u32) client.known.count {
                known := *client.known[spawn.slot];

                if known.net_id == spawn.net_id {
                    known.confirmed = true;
                    known.confirmed_after = client.snapshot_sequence;
                }
            }

            remove spawn;
            break;
        }
    }

    net.epoch += 1;

    // The client's point of view: where its first positioned entity is.
    client.has_center = false;

    for net.entities {
        if it.id != 0 && it.owner == client.id && it.has_position {
            client.center = it.position;
            client.has_center = true;
            break;
        }
    }

    // Which entities matter to this client.
    relevant: [..] u32;
    relevant.allocator = temp;

    consider :: (net: *Net, client: *Net_Client, relevant: *[..] u32, slot: u32) {
        entry := *net.entities[slot];
        if entry.id == 0 return;

        known := *client.known[slot];
        if known.epoch == net.epoch return;

        mine := entry.owner == client.id;
        include := mine || entry.always || !client.has_center;

        if !include {
            limit := net.config.relevance_radius;
            if known.net_id == entry.id limit *= 1.15;
            include = length(entry.position - client.center) <= limit;
        }

        if include {
            known.epoch = net.epoch;
            array_add(relevant, slot);
        }
    }

    if client.has_center {
        candidates: [..] u32;
        candidates.allocator = temp;
        grid_query(*net.grid, client.center, config.relevance_radius * 1.15, *candidates);
        for candidates consider(net, client, *relevant, it);
        for net.always_relevant consider(net, client, *relevant, it);

        // Owned entities that are not near the center (or not positioned) are still ours.
        for net.entities if it.id != 0 && it.owner == client.id consider(net, client, *relevant, cast(u32) it_index);
    } else {
        for net.entities consider(net, client, *relevant, cast(u32) it_index);
    }

    // Entities that left (despawned, or out of range) or whose slot was reused.
    for *known: client.known {
        if known.net_id == 0 continue;

        entry := *net.entities[it_index];
        gone := known.epoch != net.epoch || entry.id != known.net_id;

        if !gone continue;

        bytes := pack_message(.DESPAWN, Env.Despawn.{ net_id = known.net_id });

        conn_send_reliable(*client.conn, bytes, net.now);
        known.net_id = 0;
        known.baseline.tick = 0;
        known.baseline.mask = 0;
        known.accumulator = 0;
    }

    scratch: Entity_State;
    scratch.data.allocator = temp;

    // Entities the client does not have yet are spawned with their whole state.
    for relevant {
        entry := *net.entities[it];
        known := *client.known[it];

        if known.net_id != 0 continue;

        capture_state(world, schema, entry.entity, *scratch);
        message := send_spawn(net, client, entry, *scratch, tick);

        array_add(*client.unconfirmed, .{ it, entry.id, message });

        known.net_id = entry.id;
        known.confirmed = false;
        known.baseline.tick = 0;
        known.baseline.mask = 0;
        known.accumulator = 0;
        known.spawn_tick = tick;
    }

    // Who gets an update this time, in order of priority.
    candidates: [..] Candidate;
    candidates.allocator = temp;

    for relevant {
        entry := *net.entities[it];
        known := *client.known[it];

        if known.spawn_tick == tick continue;

        mine := entry.owner == client.id;
        rate: float = 1;

        if !mine && !entry.always && client.has_center {
            rate = update_rate(config, length(entry.position - client.center));
        }

        known.accumulator = min(known.accumulator + rate, 1000);
        if known.accumulator < 1 && !mine continue;

        array_add(*candidates, .{ it, known.accumulator + ifx mine then 1000.0 else 0.0, mine });
    }

    quick_sort(candidates, (a: Candidate, b: Candidate) -> s64 {
        if a.priority != b.priority return ifx a.priority > b.priority then -1 else 1;
        if a.slot != b.slot return ifx a.slot < b.slot then -1 else 1;
        return 0;
    });

    // The snapshot itself.
    client.snapshot_sequence += 1;
    sequence := client.snapshot_sequence;
    pending := *client.pending[sequence % SNAPSHOT_HISTORY];
    pending.sequence = sequence;
    pending.tick = tick;
    pending.entries.count = 0;
    pending.bytes.count = 0;

    w := *net.writer;

    reset(w);
    put_u8(w, cast(u8) Message_Kind.SNAPSHOT);
    put_varint_field(w, 1, tick);
    put_varint_field(w, 2, client.commands.last_processed);
    put_fixed64_field(w, 3, double_bits(net.game.time.time));
    put_varint_field(w, 5, sequence);

    sent := 0;
    budget := config.bandwidth_budget;

    wire_map = net_wire_map(net);
    defer wire_map = .{};

    for candidates {
        entry := *net.entities[it.slot];
        known := *client.known[it.slot];

        capture_state(world, schema, entry.entity, *scratch);
        scratch.tick = tick;

        sendable, changed := encode_entity_update(net, entry, known, *scratch, tick);
        if !sendable continue;

        size := net.entity_writer.data.count;
        if budget > 0 && w.data.count + size + 4 > budget && sent > 0 && !it.owned continue;

        put_tag(w, 4, .LENGTH);
        put_varint(w, cast(u64) size);
        put_bytes(w, net.entity_writer.data);
        sent += 1;
        known.accumulator = 0;
        if changed known.last_diff_sequence = sequence;

        offset := pending.bytes.count;

        array_resize(*pending.bytes, offset + schema.state_size, initialize = false);
        memcpy(pending.bytes.data + offset, scratch.data.data, schema.state_size);
        array_add(*pending.entries, .{ it.slot, entry.id, scratch.mask, offset });
    }

    client.last_snapshot_tick = tick;
    conn_send_unreliable(*client.conn, w.data);

    stats := *client.conn.stats;
    stats.snapshots_sent += 1;
    stats.entities_sent += sent;
    stats.snapshot_bytes_out += w.data.count;
    stats.max_snapshot_bytes = max(stats.max_snapshot_bytes, cast(s64) w.data.count);
    count(.NET_ENTITIES_REPLICATED, sent);
}

// Writes the reliable spawn message for an entity.
send_spawn :: (net: *Net, client: *Net_Client, entry: *Server_Entity, state: *Entity_State, tick: u32) -> u16 {
    w: Byte_Writer;
    w.data.allocator = temp;
    put_u8(*w, cast(u8) Message_Kind.SPAWN);
    put_varint_field(*w, 1, entry.id);
    put_varint_field(*w, 2, entry.owner);
    put_varint_field(*w, 3, tick);

    wire_map = net_wire_map(net);
    defer wire_map = .{};

    for net.schema.components {
        if !state_has(state, it_index) continue;

        put_tag(*w, 4, .LENGTH);
        outer := begin_block(*w);

        put_varint_field(*w, 1, cast(u64) it_index + 1);
        put_tag(*w, 2, .LENGTH);
        inner := begin_block(*w);

        encode_struct(*w, it.codec, state_component(*net.schema, state, it_index));
        end_block(*w, inner);
        end_block(*w, outer);
    }

    return conn_send_reliable(*client.conn, w.data, net.now);
}

// Encodes what changed in an entity since the client's baseline into `net.entity_writer`. False if
// nothing did. Also says whether it is a real change (rather than a restatement of the baseline).
encode_entity_update :: (net: *Net, entry: *Server_Entity, known: *Known_Entity, state: *Entity_State,
                         tick: u32) -> sendable: bool, changed: bool {
    schema := *net.schema;
    base := *known.baseline;
    use_base := base.tick != 0 && tick - base.tick < cast(u32) (12 * net.snapshot_interval)
                && base.data.count == schema.state_size;

    w := *net.entity_writer;

    reset(w);
    put_varint_field(w, 1, entry.id);
    if use_base put_varint_field(w, 2, base.tick);

    header := w.data.count;

    for schema.components {
        present := state_has(state, it_index);
        had := use_base && state_has(base, it_index);

        if !present {
            if had put_varint_field(w, 4, cast(u64) it_index + 1);
            continue;
        }

        value := state_component(schema, state, it_index);
        baseline: *u8;

        if had {
            baseline = state_component(schema, base, it_index);
            if struct_equal(it.codec, value, baseline) continue;
        }

        put_tag(w, 3, .LENGTH);
        outer := begin_block(w);

        put_varint_field(w, 1, cast(u64) it_index + 1);
        put_tag(w, 2, .LENGTH);
        inner := begin_block(w);

        encode_struct(w, it.codec, value, baseline);
        end_block(w, inner);
        end_block(w, outer);
    }

    changed = w.data.count > header || !use_base;

    // Nothing differs from the baseline, but the client may still hold a change we sent after it
    // (a value that went back): say "same as the baseline" until that is settled.
    dirty := known.last_diff_sequence > known.acked_sequence;

    sendable = changed || dirty;

    return sendable, changed;
}
