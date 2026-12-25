// The client: joining, applying what the server sends, predicting the local player and
// interpolating everyone else.

#scope_module

PREDICTED_HISTORY :: 128;
MAX_BASELINE_AGE :: 120;

// Drains the transport on a client: handshake replies, snapshots, spawns, RPCs.
client_receive :: (net: *Net) {
    event: Transport_Event;

    while poll(net.transport, *event) {
        if event.kind == .PACKET {
            count(.NET_BYTES_RECEIVED, event.data.count);
            client_handle_packet(net, event.data);
        } else if event.kind == .DISCONNECTED && net.state == .CONNECTED {
            client_lost(net, "connection closed");
        }
    }

    if net.state == .CONNECTED && net.now - net.conn.last_receive > net.config.timeout {
        client_lost(net, "timed out");
    }

    if net.state == .CONNECTING && net.now - net.connect_started > net.config.timeout {
        net.state = .DISCONNECTED;
        set_reason(net, "no answer from the server");
        if net.config.on_disconnected net.config.on_disconnected(net, net.reject_reason);
    }
}

// Stores a copy of a reject or disconnect reason, replacing the old one.
set_reason :: (net: *Net, reason: string) {
    if net.reject_reason.count free(net.reject_reason.data);
    net.reject_reason = copy_string(reason);
}

// Marks the connection lost (timeout, kick) and leaves the entities in place for a reconnect.
client_lost :: (net: *Net, reason: string) {
    net.state = .DISCONNECTED;
    if net.config.on_disconnected net.config.on_disconnected(net, reason);
}

// Handles one datagram from the server: connection control packets, or data through the channel.
client_handle_packet :: (net: *Net, data: [] u8) {
    if !data.count return;

    kind := cast(Packet_Kind) (data[0] & 0x7F);
    body := bytes_view(data, 1, data.count - 1);

    if kind == {
        case .ACCEPT;
            if net.state != .CONNECTING return;

            welcome, error := Proto.decode(Env.Welcome, body,, temp);
            if error.kind != .NONE || welcome.tick_rate > 0x7FFF_FFFF return;

            // An answer to an earlier attempt: the server's streams are not the ones this attempt starts.
            if welcome.attempt != net.attempt return;

            why := compare_schema(*net.schema, welcome.components);

            if why.count {
                net.state = .REJECTED;
                set_reason(net, why);
                return;
            }

            net.client_id = welcome.client_id;
            if welcome.token.count == 16 memcpy(net.token.bytes.data, welcome.token.data, 16);

            net.has_token = true;
            net.resumed = welcome.resumed;
            net.server_tick_rate = cast(s32) welcome.tick_rate;
            net.server_dt = 1.0 / cast(float) max(welcome.tick_rate, 1);
            net.state = .CONNECTED;
            conn_init(*net.conn, net.config.mtu);
            net.conn.last_receive = net.now;
            net.conn.last_send = net.now;

            if net.config.on_connected net.config.on_connected(net);
        case .REJECT;
            if net.state != .CONNECTING return;

            reject, error := Proto.decode(Env.Reject, body,, temp);

            net.state = .REJECTED;
            set_reason(net, reject.reason);
            if net.config.on_disconnected net.config.on_disconnected(net, net.reject_reason);
        case .DISCONNECT;
            if net.state == .CONNECTED || net.state == .CONNECTING client_lost(net, "disconnected by the server");
        case .DATA;
            if net.state != .CONNECTED return;

            net.conn.last_receive = net.now;
            if conn_receive(*net.conn, net.now, data) client_process_messages(net);

            clear_inbox(*net.conn);
        case; // client-to-server kinds and unknown bytes are ignored
    }
}

// Dispatches the messages the channel delivered, in order.
client_process_messages :: (net: *Net) {
    for m: net.conn.inbox {
        bytes := message_bytes(*net.conn, m);
        if !bytes.count continue;

        body := bytes_view(bytes, 1, bytes.count - 1);
        kind := cast(Message_Kind) bytes[0];

        if kind == {
            case .SNAPSHOT; apply_snapshot(net, body);
            case .SPAWN; apply_spawn(net, body);
            case .DESPAWN; apply_despawn(net, body);
            case .RPC; receive_rpc(net, 0, body, m.reliable);
            case; // client-to-server kinds and unknown bytes are ignored
        }
    }
}

// Releases what a client entity owns.
free_client_entity :: (ce: *Client_Entity) {
    for *ce.history array_free(it.data);
}

// Removes every entity the server sent (a reset before reconnecting).
client_reset_world :: (net: *Net) {
    for *net.remote {
        if it.id != 0 despawn(*net.game.world, it.entity);
        free_client_entity(it);
        it.* = .{};
    }

    net.predicted_entity = NO_ENTITY;
    net.predicted_id = 0;
    net.local_commands.count = 0;
    net.acked_command = 0;
    net.last_server_tick = 0; // a restarted server counts from the start again
    net.last_server_time = 0;
    net.last_acks_sent = 0;
    net.snapshot_acks = 0;
    net.snapshot_ack_bits = 0;
    net.snapshot_seen = false;
    net.time_synced = false;
    net.smoothing_offset = .{};
    net.applied_offset = .{};
    for *net.predicted it.tick = 0;
}

// A client's states keep each entity reference as the server's net id, in an `Entity` of generation
// zero, which no entity has: the target may spawn later, or again. `resolved_component` and
// `fill_references` turn them into local handles on the way into the world.
wire_to_reference :: (user: *void, id: u32) -> Entity {
    return .{ id, 0 };
}

is_reference :: (e: Entity) -> bool {
    return e.generation == 0 && e.index != 0;
}

// The offsets of the references in a value decoded from a message.
find_references :: (codec: *Struct_Codec, value: *u8, offset: s64, found: *[..] s64) {
    for *codec.fields {
        at := offset + it.offset;

        if it.kind == {
            case .ENTITY;
                if is_reference((cast(*Entity) (value + at)).*) array_add(found, at);
            case .STRUCT;
                find_references(it.nested, value, at, found);
            case .ARRAY;
                for element: 0..it.count - 1 {
                    item := at + element * it.element_stride;

                    if it.element == .STRUCT find_references(it.nested, value, item, found);
                    else if it.element == .ENTITY && is_reference((cast(*Entity) (value + item)).*) array_add(found, item);
                }
            case; // other kinds hold no entity
        }
    }
}

// Component `index` of `state` as the world holds it, in temporary storage when it has references.
// One whose target is not here reads as `NO_ENTITY`.
resolved_component :: (net: *Net, state: *Entity_State, index: s64) -> *u8 {
    component := *net.schema.components[index];
    value := state_component(*net.schema, state, index);

    references: [..] s64;
    references.allocator = temp;
    find_references(component.codec, value, 0, *references);

    if !references.count return value;

    copy := cast(*u8) talloc(component.size);

    memcpy(copy, value, component.size);

    for references {
        reference := cast(*Entity) (copy + it);
        reference.* = wire_to_entity(net, reference.index);
    }

    return copy;
}

// Points the components that name net id `id` at its new local entity. Only those members are
// written: the rest of the component may have changed since the server's state.
fill_references :: (net: *Net, id: u32, target: Entity) {
    world := *net.game.world;

    for *ce: net.remote {
        if ce.id == 0 continue;

        state := history_at(ce, ce.last_tick);
        if !state continue;

        for component: net.schema.components {
            if !state_has(state, it_index) continue;

            value := state_component(*net.schema, state, it_index);
            references: [..] s64;
            references.allocator = temp;
            find_references(component.codec, value, 0, *references);

            if !references.count continue;

            live := component_pointer(world, ce.entity, component.id);
            if !live continue;

            for references {
                reference := (cast(*Entity) (value + it)).*;
                if reference.index == id {
                    (cast(*Entity) (live + it)).* = target;
                }
            }
        }
    }
}

// Creates the local entity for a server spawn message and fills in its components.
apply_spawn :: (net: *Net, body: [] u8) {
    world := *net.game.world;
    schema := *net.schema;

    r := reader_of(body);
    id, owner, tick: u32;
    updates: [..][] u8;
    updates.allocator = temp;

    while more(*r) {
        number, type := get_tag(*r);
        if number == 0 break;

        if number == 1 && type == .VARINT id = get_varint32(*r);
        else if number == 2 && type == .VARINT owner = get_varint32(*r);
        else if number == 3 && type == .VARINT tick = get_varint32(*r);
        else if number == 4 && type == .LENGTH array_add(*updates, get_block(*r));
        else skip_value(*r, type);
    }

    if r.failed || id == 0 return;

    slot := id_slot(id);
    if slot == NO_SLOT return;
    if net.remote.count <= slot array_resize(*net.remote, slot + 1);

    ce := *net.remote[slot];

    // The same entity again (a resend after reconnecting): nothing to do. A different one in the slot is stale.
    if ce.id == id return;

    if ce.id != 0 {
        despawn(world, ce.entity);
        free_client_entity(ce);
        ce.* = .{};
    }

    state: Entity_State;
    state.data.allocator = temp;
    state_reset(schema, *state);
    state.tick = tick;
    apply_component_updates(net, *state, null, updates);

    e := spawn(world);

    add(world, e, Networked.{ id = id, owner = owner });

    for schema.components {
        if !state_has(*state, it_index) continue;
        add_raw(world, e, it.id, resolved_component(net, *state, it_index));
    }

    ce.id = id;
    ce.entity = e;
    ce.owner = owner;
    ce.last_tick = tick;
    remember_state(net, ce, *state);
    fill_references(net, id, e);

    if net.transform_index >= 0 && state_has(*state, net.transform_index) {
        transform := <<cast(*Transform) state_component(schema, *state, net.transform_index);
        push_sample(ce, server_time_of(net, tick), transform);
    }

    if owner == net.client_id && owner != 0 {
        net.predicted_entity = e;
        net.predicted_id = id;
    }
}

// Destroys the local entity for a server despawn message.
apply_despawn :: (net: *Net, body: [] u8) {
    r := reader_of(body);
    id: u32;

    while more(*r) {
        number, type := get_tag(*r);
        if number == 1 && type == .VARINT id = get_varint32(*r);
        else if number == 0 break;
        else skip_value(*r, type);
    }

    if r.failed return;

    ce := net_remote(net, id);
    if !ce return;

    despawn(*net.game.world, ce.entity);

    if net.predicted_id == id {
        net.predicted_entity = NO_ENTITY;
        net.predicted_id = 0;
    }

    free_client_entity(ce);
    ce.* = .{};
}

// The server time of a tick: tick 1 is the state before the first fixed step.
server_time_of :: (net: *Net, tick: u32) -> float64 {
    return cast(float64) (tick - 1) * cast(float64) net.server_dt;
}

// Stores `state` in the entity's history (replacing the oldest entry).
remember_state :: (net: *Net, ce: *Client_Entity, state: *Entity_State) {
    slot := *ce.history[ce.history_next];
    ce.history_next = (ce.history_next + 1) % 16;
    state_copy(slot, state);
}

// The state this entity had at server tick `tick`, or null when it is no longer in the history ring.
history_at :: (ce: *Client_Entity, tick: u32) -> *Entity_State {
    for *ce.history if it.tick == tick && it.data.count return it;
    return null;
}

// Records a received transform for interpolation (a ring of the newest 8).
push_sample :: (ce: *Client_Entity, time: float64, transform: Transform) {
    // Samples must be in time order; a late one replaces nothing.
    newest := ce.sample_next - 1;
    if newest < 0 newest += 8;
    if ce.sample_count && ce.samples[newest].time >= time return;

    ce.samples[ce.sample_next] = .{ time, transform };
    ce.sample_next = (ce.sample_next + 1) % 8;
    ce.sample_count = min(ce.sample_count + 1, 8);
}

// Decodes `Component_Update` messages into `state`, on top of `base`'s values where it has them.
apply_component_updates :: (net: *Net, state: *Entity_State, base: *Entity_State, updates: [][] u8) {
    schema := *net.schema;

    for update: updates {
        r := reader_of(update);
        index: u32;
        data: [] u8;

        while more(*r) {
            number, type := get_tag(*r);
            if number == 0 break;

            if number == 1 && type == .VARINT index = get_varint32(*r);
            else if number == 2 && type == .LENGTH data = get_block(*r);
            else skip_value(*r, type);
        }

        if r.failed || index == 0 || index > cast(u32) schema.components.count continue;

        i := cast(s64) index - 1;

        target := state_component(schema, state, i);

        if base && state_has(base, i) {
            memcpy(target, state_component(schema, base, i), schema.components[i].size);
        } else {
            init_default(*schema.components[i], target);
        }

        wire_map = net_wire_map(net);
        wire_map.entity_from_wire = wire_to_reference;
        decode_struct(data, schema.components[i].codec, target);
        wire_map = .{};
        state_set(state, i, true);
    }
}

Entity_Update_View :: struct {
    net_id: u32;
    baseline_tick: u32;
    components: [..][] u8;
    removed: [..] u32;
}

// Decodes a snapshot against the baselines it names, updating histories and the world.
apply_snapshot :: (net: *Net, body: [] u8) {
    schema := *net.schema;
    r := reader_of(body);

    tick, input_tick, sequence: u32;
    time: float64;
    raw: [..][] u8;
    raw.allocator = temp;

    while more(*r) {
        number, type := get_tag(*r);
        if number == 0 break;

        if number == 1 && type == .VARINT tick = get_varint32(*r);
        else if number == 2 && type == .VARINT input_tick = get_varint32(*r);
        else if number == 3 && type == .FIXED64 time = bits_double(get_fixed64(*r));
        else if number == 5 && type == .VARINT sequence = get_varint32(*r);
        else if number == 4 && type == .LENGTH array_add(*raw, get_block(*r));
        else skip_value(*r, type);
    }

    if r.failed || tick == 0 return;

    net.conn.stats.snapshots_received += 1;

    // Remember it for acknowledgement, whatever its age.
    note_snapshot_received(net, sequence);

    // A snapshot reordered behind a newer one still goes into the entities' histories (the server
    // may use it as a baseline, since we acknowledged it) but changes nothing visible.
    newest := tick > net.last_server_tick;

    if newest {
        net.last_server_tick = tick;
        update_clock(net, time);
    }

    entities_updated := 0;

    for bytes: raw {
        er := reader_of(bytes);
        id, baseline_tick: u32;
        updates: [..][] u8;
        updates.allocator = temp;
        removed: [..] u32;
        removed.allocator = temp;

        while more(*er) {
            number, type := get_tag(*er);
            if number == 0 break;

            if number == 1 && type == .VARINT id = get_varint32(*er);
            else if number == 2 && type == .VARINT baseline_tick = get_varint32(*er);
            else if number == 3 && type == .LENGTH array_add(*updates, get_block(*er));
            else if number == 4 && type == .VARINT array_add(*removed, get_varint32(*er));
            else skip_value(*er, type);
        }

        if er.failed continue;

        ce := net_remote(net, id);
        if !ce continue;

        base: *Entity_State;

        if baseline_tick != 0 {
            base = history_at(ce, baseline_tick);
            if !base continue; // too old to decode; the server will send a fresh one
        }

        state: Entity_State;
        state.data.allocator = temp;
        state_reset(schema, *state);
        state.tick = tick;

        if base {
            state.mask = base.mask;
            memcpy(state.data.data, base.data.data, schema.state_size);
        }

        apply_component_updates(net, *state, base, updates);
        for removed if it >= 1 && it <= cast(u32) schema.components.count state_set(*state, cast(s64) it - 1, false);

        remember_state(net, ce, *state);

        if tick > ce.last_tick {
            ce.last_tick = tick;
            ce.updates += 1;
            apply_remote_state(net, ce, *state, time);
            entities_updated += 1;
        }
    }

    count(.NET_ENTITIES_REPLICATED, entities_updated);

    if !newest return;
    if net.predicted_id != 0 reconcile(net, input_tick);

    // Commands the server has run are no longer needed for replay.
    net.acked_command = max(net.acked_command, input_tick);
    while net.local_commands.count && net.local_commands[0].tick <= net.acked_command {
        array_ordered_remove_by_index(*net.local_commands, 0);
    }
}

// Notes that snapshot `sequence` arrived, for the acknowledgement in the next input packet.
note_snapshot_received :: (net: *Net, sequence: u32) {
    if sequence == 0 return;

    if !net.snapshot_seen || sequence > net.snapshot_acks {
        if net.snapshot_seen {
            shift := sequence - net.snapshot_acks;
            if shift >= 32 net.snapshot_ack_bits = 0;
            else net.snapshot_ack_bits <<= shift;
            if shift <= 32 net.snapshot_ack_bits |= cast(u32) 1 << (shift - 1);
        }

        net.snapshot_acks = sequence;
        net.snapshot_seen = true;
    } else {
        behind := net.snapshot_acks - sequence;
        if behind >= 1 && behind <= 32 net.snapshot_ack_bits |= cast(u32) 1 << (behind - 1);
    }
}

// Follows the server's clock: how far ahead of ours it is, and how steady the arrivals are.
update_clock :: (net: *Net, server_time: float64) {
    sample := server_time - net.now;

    if !net.time_synced {
        net.time_offset = sample;
        net.time_synced = true;
    } else {
        error := sample - net.time_offset;

        if abs(error) > 1 {
            net.time_offset = sample;
        } else {
            net.time_offset += error * 0.1;
            net.server_time_jitter = 0.9 * net.server_time_jitter + 0.1 * cast(float) abs(error);
        }
    }

    net.last_server_time = server_time;
}

// Writes the server's component values into the world for a remote (or unpredicted) entity.
apply_remote_state :: (net: *Net, ce: *Client_Entity, state: *Entity_State, time: float64) {
    world := *net.game.world;
    schema := *net.schema;
    predicted := ce.id == net.predicted_id && net.predict != null;

    for schema.components {
        i := cast(s64) it_index;

        if !state_has(state, i) {
            remove_raw(world, ce.entity, it.id);
            continue;
        }

        value := resolved_component(net, state, i);

        if cast(s32) i == net.transform_index {
            // Remote transforms are interpolated; a predicted one is handled by reconciliation.
            transform := <<cast(*Transform) value;

            if !predicted {
                push_sample(ce, time, transform);
                if !has_raw(world, ce.entity, it.id) add_raw(world, ce.entity, it.id, value);
            } else if !has_raw(world, ce.entity, it.id) {
                add_raw(world, ce.entity, it.id, value);
            }

            continue;
        }

        if predicted continue; // the owner's components come through `reconcile`

        add_raw(world, ce.entity, it.id, value);
    }
}

// Compares what we predicted for the last command the server ran with what the server says, and
// if they differ, rewinds to the server's state and runs the unacknowledged commands again.
reconcile :: (net: *Net, input_tick: u32) {
    if !net.predict || input_tick == 0 return;

    ce := net_remote(net, net.predicted_id);
    if !ce return;

    world := *net.game.world;
    schema := *net.schema;

    // The newest server state we hold for the entity.
    server_state: *Entity_State;

    for *ce.history if it.tick != 0 && (!server_state || it.tick > server_state.tick) server_state = it;
    if !server_state return;

    predicted := find_predicted(net, input_tick);
    differs := !predicted;

    if predicted {
        if predicted.mask != server_state.mask differs = true;

        for schema.components {
            if differs break;
            if !state_has(server_state, it_index) continue;

            ours := state_component(schema, predicted, it_index);
            theirs := resolved_component(net, server_state, it_index);

            if !struct_near(it.codec, ours, theirs, net.config.reconcile_tolerance) differs = true;
        }
    }

    if !differs return;

    net.corrections += 1;
    before := ifx net.transform_index >= 0 then position_of(world, ce.entity) else Vec3.{};

    // Rewind: the server's values replace ours.
    for schema.components {
        i := cast(s64) it_index;

        if !state_has(server_state, i) {
            remove_raw(world, ce.entity, it.id);
        } else {
            add_raw(world, ce.entity, it.id, resolved_component(net, server_state, i));
        }
    }

    // Replay what the server has not run yet.
    for command: net.local_commands {
        if command.tick <= input_tick continue;
        copy := command;
        net.predict(net.game, ce.entity, *copy);
        record_predicted(net, ce.entity, command.tick);
    }

    // What the server gave us is also the truth for the command it just ran.
    after := ifx net.transform_index >= 0 then position_of(world, ce.entity) else Vec3.{};
    jump := before - after;

    if net.config.smoothing && length(jump) <= net.config.snap_distance {
        net.smoothing_offset += jump;
    } else {
        net.smoothing_offset = .{};
    }
}

// The entity's position, or zero when it has no transform.
position_of :: (world: *World, e: Entity) -> Vec3 {
    transform := get(world, e, Transform);
    if !transform return .{};
    return transform.position;
}

// The predicted state stored for `tick`, or null when it was overwritten.
find_predicted :: (net: *Net, tick: u32) -> *Entity_State {
    if !net.predicted.count return null;
    slot := *net.predicted[tick % PREDICTED_HISTORY];
    if slot.tick != tick return null;
    return slot;
}

// Stores the entity's state after command `tick` in the prediction history.
record_predicted :: (net: *Net, e: Entity, tick: u32) {
    if !net.predicted.count array_resize(*net.predicted, PREDICTED_HISTORY);

    slot := *net.predicted[tick % PREDICTED_HISTORY];
    capture_state(*net.game.world, *net.schema, e, slot);
    slot.tick = tick;
}

// The client's fixed step: samples input, runs `predict`, records the predicted state.
client_fixed :: (net: *Net) {
    if net.state != .CONNECTED return;

    command: Input_Command;
    if net.sample_input net.sample_input(net.game, *command);

    net.command_tick += 1;
    command.tick = net.command_tick;

    e := net.predicted_entity;

    if net.predict && alive(*net.game.world, e) {
        net.predict(net.game, e, *command);
        record_predicted(net, e, command.tick);
    }

    if net.local_commands.count >= 256 array_ordered_remove_by_index(*net.local_commands, 0);

    array_add(*net.local_commands, command);
}

// Takes the visual smoothing offset back off the transforms before the simulation runs.
client_undo_smoothing :: (net: *Net) {
    if net.applied_offset == .{} return;

    transform := get(*net.game.world, net.predicted_entity, Transform);
    if transform transform.position -= net.applied_offset;
    net.applied_offset = .{};
}

// Per frame: interpolates remote entities and lays the smoothing offset over the predicted one.
client_update :: (net: *Net) {
    if net.state != .CONNECTED return;

    world := *net.game.world;
    dt := net.game.time.dt;

    interval := cast(float) net.snapshot_interval * net.server_dt;
    target_delay := net.config.interpolation_delay;

    if target_delay <= 0 target_delay = max(2 * interval, interval + 3 * net.server_time_jitter);

    net.interp_delay += (target_delay - net.interp_delay) * 0.1;
    if net.interp_delay == 0 net.interp_delay = target_delay;

    if net.time_synced && net.transform_index >= 0 {
        render_time := net.now + net.time_offset - cast(float64) net.interp_delay;

        for *net.remote {
            if it.id == 0 || it.sample_count == 0 continue;
            if it.id == net.predicted_id && net.predict continue;

            transform := get(world, it.entity, Transform);
            if !transform continue;

            transform.* = sample_transform(it, render_time, net.config.max_extrapolation);
        }
    }

    if net.smoothing_offset != .{} {
        decay := pow(0.5, dt / max(net.config.smoothing_half_life, 0.001));

        net.smoothing_offset *= decay;
        if length(net.smoothing_offset) < 0.0005 net.smoothing_offset = .{};

        transform := get(world, net.predicted_entity, Transform);

        if transform {
            transform.position += net.smoothing_offset;
            net.applied_offset = net.smoothing_offset;
        }
    }
}

// The interpolated transform of an entity at server time `t`: between the two samples around it,
// held at the oldest before them, and carried forward at the last velocity (briefly) after them.
sample_transform :: (ce: *Client_Entity, t: float64, max_extrapolation: float) -> Transform {
    // Newest first.
    count := ce.sample_count;
    newest := net_sample(ce, 0);

    if t >= newest.time {
        if count < 2 return newest.transform;

        previous := net_sample(ce, 1);
        span := newest.time - previous.time;

        if span <= 0.0001 return newest.transform;

        ahead := cast(float) min(t - newest.time, cast(float64) max_extrapolation);
        result := newest.transform;
        velocity := (newest.transform.position - previous.transform.position) / cast(float) span;

        result.position += velocity * ahead;

        return result;
    }

    for i: 1..count - 1 {
        older := net_sample(ce, i);

        if t >= older.time {
            newer := net_sample(ce, i - 1);
            span := newer.time - older.time;
            alpha: float = ifx span > 0 then cast(float) ((t - older.time) / span) else 1.0;
            return lerp_transform(older.transform, newer.transform, alpha);
        }
    }

    return net_sample(ce, count - 1).transform;
}

// Sends the client's packet for this frame: input (redundantly), acks, reliable messages.
client_send :: (net: *Net) {
    before := net.conn.stats.bytes_out;

    if net.state == .CONNECTING {
        if net.now - net.last_connect_attempt >= net.config.connect_retry {
            net.last_connect_attempt = net.now;
            send_connect(net);
        }

        return;
    }

    if net.state != .CONNECTED return;

    changed := net.command_tick != net.last_sent_command || net.snapshot_acks != net.last_acks_sent;

    if changed {
        net.last_sent_command = net.command_tick;
        net.last_acks_sent = net.snapshot_acks;
        send_input(net);
    }

    conn_flush(*net.conn, net.now, net.transport, net.server_peer, 0, net.config.keepalive);
    count(.NET_BYTES_SENT, net.conn.stats.bytes_out - before);
}

// Queues the newest input commands, with the snapshot acknowledgement.
send_input :: (net: *Net) {
    push_allocator(temp);

    batch: Env.Input_Batch;
    batch.ack_snapshot = net.snapshot_acks;
    batch.ack_bits = net.snapshot_ack_bits;

    first := max(0, net.local_commands.count - net.config.input_redundancy);

    for i: first..net.local_commands.count - 1 {
        c := net.local_commands[i];
        item := Env.Input_Cmd.{ tick = c.tick, actions = c.actions, move_x = c.move.x, move_y = c.move.y,
            look_yaw = c.look.x, look_pitch = c.look.y };

        array_add(*batch.commands, item);
        for a: c.axes array_add(*batch.commands[batch.commands.count - 1].axes, a);
    }

    bytes := pack_message(.INPUT, batch);

    conn_send_unreliable(*net.conn, bytes);
}

// Sends (or repeats) the connect request until the server answers.
send_connect :: (net: *Net) {
    hello := Env.Hello.{ protocol = PROTOCOL_VERSION, schema_hash = net.schema.hash, name = net.config.name, attempt = net.attempt };
    if net.has_token hello.token = .{ 16, net.token.bytes.data };

    hello.components = component_descs(net);

    bytes := pack_packet(.CONNECT, hello);

    send(net.transport, net.server_peer, bytes);
}

// The map `net` encodes and decodes with.
net_wire_map :: (net: *Net) -> Wire_Map {
    return .{ net, entity_to_wire, wire_to_entity, asset_to_wire, wire_to_asset };
}

// Asset handles travel as the asset's name, as scenes hold them.
asset_to_wire :: (user: *void, handle: *Type_Info_Struct, value: *u8) -> string {
    net := cast(*Net) user;
    raw := cast(*u32) value;

    if !raw[1] return "";

    type := asset_type_of(handle);

    if !type {
        warn_unsent_asset(handle, "is not a registered asset type");
        return "";
    }

    name := slot_name(type.pool(*net.game.assets, type), raw[0], raw[1]);
    if !name.count warn_unsent_asset(handle, "has no name or was removed");

    return name;
}

// The handle here of the asset the other side named. A client loads or waits for one it does not
// have, as a scene does. A server only takes what it already has, so that a client cannot make it
// read files or fill its pools.
wire_to_asset :: (user: *void, handle: *Type_Info_Struct, name: string, value: *u8) {
    net := cast(*Net) user;
    raw := cast(*u32) value;
    raw[0], raw[1] = 0, 0;

    type := asset_type_of(handle);
    if !type || !name.count return;

    pool := type.pool(*net.game.assets, type);
    index := find_slot(pool, name);

    if index < 0 index = find_missing(pool, name);

    if index >= 0 {
        raw[0], raw[1] = cast(u32) index, pool.generations[index];
        return;
    }

    if net.role == .SERVER return;

    loaded: bool;
    raw[0], raw[1], loaded = asset_handle_by_name(*net.game.assets, type, name, load_files = is_inside_root(name));

    if !loaded log("Net: the % '%' is not loaded", type.name, name, level = .WARNING);
}

// Whether a path someone else sent stays under the asset root.
is_inside_root :: (path: string) -> bool {
    if path.count == 0 || path[0] == #char "/" || path[0] == #char "\\" return false;
    if path.count > 1 && path[1] == #char ":" return false;

    return !contains(path, "..");
}

// The handle types whose unsent values have been reported.
unsent_assets: [..] *Type_Info_Struct;

warn_unsent_asset :: (handle: *Type_Info_Struct, why: string) {
    for unsent_assets if it == handle return;
    array_add(*unsent_assets, handle,, context.default_allocator);

    log("Net: a handle to '%' that % is sent empty", handle_target(handle).name, why, level = .WARNING);
}

// Entity handles inside components travel as network ids.
entity_to_wire :: (user: *void, entity: Entity) -> u32 {
    net := cast(*Net) user;
    networked := get(*net.game.world, entity, Networked);

    if !networked return 0;
    if net.role == .SERVER && !is_net_id_of(net, networked.id, entity) return 0; // it gets its id in the next step

    return networked.id;
}

// The entity-reference hook for components that hold net ids: maps a server id to the local entity.
wire_to_entity :: (user: *void, id: u32) -> Entity {
    net := cast(*Net) user;

    if net.role == .CLIENT {
        ce := net_remote(net, id);
        if ce return ce.entity;
        return NO_ENTITY;
    }

    slot := id_slot(id);
    if id == 0 || slot >= cast(u32) net.entities.count return NO_ENTITY;
    if net.entities[slot].id != id return NO_ENTITY;

    return net.entities[slot].entity;
}
