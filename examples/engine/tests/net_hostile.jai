// Packets no honest peer sends: every size and number read from the wire may be anything.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

// Varints that are too big for what they are read into: a u32, an s64 (as a count), a sum with a position.
NET_HUGE :: u64.[1 << 32, 0x7FFF_FFFF_FFFF_FFFF, 0x8000_0000_0000_0000, 0xFFFF_FFFF_FFFF_FFFF];

net_hostile_writer :: () -> Byte_Writer {
    w: Byte_Writer;
    w.data.allocator = temp;
    return w;
}

// A data packet that starts an item of `type`; `sequence` must differ from packet to packet.
net_hostile_packet :: (sequence: u16, type: Item_Type) -> Byte_Writer {
    w := net_hostile_writer();

    put_u8(*w, cast(u8) Packet_Kind.DATA);
    put_u16(*w, sequence);
    for 1..PACKET_HEADER - 3 put_u8(*w, 0);

    put_u8(*w, cast(u8) type);

    return w;
}

net_hostile_spawn :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{}, Net_Health.{ hp = 5 }, Networked.{ owner = client });
}

a_reader_fails_on_sizes_and_tags_that_cannot_be :: (t: *Test) {
    for huge: NET_HUGE {
        w := net_hostile_writer();

        put_varint(*w, huge);
        put_u8(*w, 1);

        r := reader_of(w.data);

        assert(get_block(*r).count == 0 && r.failed, "a block of % bytes was read", huge);

        r = reader_of(w.data);
        assert(get_varint32(*r) == 0 && r.failed, "% was read as 32 bits", huge);
    }

    w := net_hostile_writer();

    put_varint(*w, 0xFFFF_FFFF);
    r := reader_of(w.data);

    assert(get_varint32(*r) == 0xFFFF_FFFF && !r.failed);

    r = reader_of(.[1, 2, 3]);
    get_u8(*r);
    assert(get_bytes(*r, 0x7FFF_FFFF_FFFF_FFFF).count == 0 && r.failed);

    // A field number past 32 bits, field number 0, and the wire types protobuf does not have (or dropped).
    for tag: u64.[0xFFFF_FFFF_FFFF_FFF8, 0, 1 << 3 | 3, 1 << 3 | 4, 1 << 3 | 6, 1 << 3 | 7] {
        w = net_hostile_writer();
        put_varint(*w, tag);
        r = reader_of(w.data);
        assert(get_tag(*r) == 0 && r.failed, "tag % was read", tag);
    }
} @test

a_client_cannot_stop_the_server_with_a_huge_length :: (t: *Test) {
    rig := net_rig(3, .{}, .{ on_client_connected = net_hostile_spawn });

    defer net_rig_free(rig);

    bad := net_rig_client(rig);
    good := net_rig_client(rig);

    net_rig_run(rig, 60);
    assert(bad.net.state == .CONNECTED && good.net.state == .CONNECTED);

    sequence: u16 = 30000;

    for huge: NET_HUGE for type : Item_Type.[.UNRELIABLE, .RELIABLE, .FRAGMENT] {
        w := net_hostile_packet(sequence, type);

        sequence += 1;

        if type == .RELIABLE put_u16(*w, 0);

        if type == .FRAGMENT {
            put_u16(*w, 0);
            put_u8(*w, 0);
            put_u8(*w, 2);
        }

        put_varint(*w, huge);
        send(*bad.transport, bad.net.server_peer, w.data);
        net_rig_step(rig);
    }

    // The messages inside a sound packet, too.
    for huge: NET_HUGE for kind : Message_Kind.[.INPUT, .RPC] for number : 1..5 for type : Wire_Type.[.VARINT, .LENGTH] {
        w := net_hostile_writer();

        put_u8(*w, cast(u8) kind);
        put_tag(*w, cast(u32) number, type);
        put_varint(*w, huge);
        conn_send_unreliable(*bad.net.conn, w.data);
        net_rig_step(rig);
    }

    net_rig_run(rig, 60);
    assert(good.net.state == .CONNECTED && net_remote_count(good.net) == 2);
} @test

a_server_cannot_stop_a_client_with_a_huge_number :: (t: *Test) {
    rig := net_rig(4, .{}, .{ on_client_connected = net_hostile_spawn });

    defer net_rig_free(rig);

    client := net_rig_client(rig);

    net_rig_run(rig, 60);
    assert(client.net.state == .CONNECTED && net_remote_count(client.net) == 1);

    conn := *rig.server.net.clients[0].conn;

    for huge: NET_HUGE for kind : Message_Kind.[.SNAPSHOT, .SPAWN, .DESPAWN, .RPC] for number : 1..5 {
        for type: Wire_Type.[.VARINT, .LENGTH] {
            w := net_hostile_writer();

            put_u8(*w, cast(u8) kind);
            put_tag(*w, cast(u32) number, type);
            put_varint(*w, huge);
            conn_send_unreliable(conn, w.data);
        }

        // An entity inside a snapshot, and a component inside a spawn.
        w := net_hostile_writer();

        put_u8(*w, cast(u8) kind);
        put_varint_field(*w, 1, 9999);
        put_tag(*w, 4, .LENGTH);
        block := begin_block(*w);

        put_varint_field(*w, cast(u32) number, huge);
        end_block(*w, block);
        conn_send_unreliable(conn, w.data);
        net_rig_step(rig);
    }

    // An id whose slot bits are empty names no slot.
    w := net_hostile_writer();

    put_u8(*w, cast(u8) Message_Kind.SPAWN);
    put_varint_field(*w, 1, 1 << 20);
    conn_send_unreliable(conn, w.data);

    net_rig_run(rig, 60);
    assert(client.net.state == .CONNECTED && net_remote_count(client.net) == 1);
    assert(get(*client.game.world, client.net.predicted_entity, Net_Health).hp == 5);
} @test

a_damaged_entity_reference_does_not_decode :: (t: *Test) {
    Target :: struct {
        who: Entity;
    }

    w := net_hostile_writer();

    put_varint_field(*w, 1, 1 << 40);

    target: Target;

    assert(!decode_struct(w.data, codec_for(Target), cast(*u8) *target));
} @test

a_welcome_with_an_impossible_tick_rate_is_ignored :: (t: *Test) {
    network := loopback_network(5);

    defer free_loopback(network);

    server := loopback_listen(network, "server");
    transport := loopback_client(network, "client");
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);

    net := net_join(game, "server", .{ transport = *transport });

    tick(game, 1.0 / 60);
    loopback_advance(network, 1.0 / 60);

    // Answer the CONNECT ourselves, the way a server does, but with a tick rate no s32 holds.
    event: Transport_Event;
    while poll(*server, *event) if event.kind == .PACKET break;

    welcome := Env.Welcome.{ client_id = 1, tick_rate = 0xFFFF_FFFF };
    hello, error := Proto.decode(Env.Hello, bytes_view(event.data, 1, event.data.count - 1),, temp);

    assert(error.kind == .NONE);
    welcome.attempt = hello.attempt;
    for hello.components array_add(*welcome.components, it,, temp);

    w := net_hostile_writer();

    put_u8(*w, cast(u8) Packet_Kind.ACCEPT);
    put_bytes(*w, Proto.encode(welcome,, temp));
    send(*server, event.peer, w.data);

    loopback_advance(network, 1.0 / 60);
    tick(game, 1.0 / 60);
    assert(net.state == .CONNECTING);
} @test
