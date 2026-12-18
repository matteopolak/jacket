#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

// Types generated from the schema Net derives from the component's reflection data.
Net_Wire :: #import "Extensions/Protobuf/Schema"(TEXT = #run schema_text(.[Net_Health, Net_Score]));

// A transport that forwards to another and keeps a copy of every datagram it receives.
Net_Spy :: struct {
    inner: Transport;
    packets: [..][] u8;
}

net_spy_poll :: (t: *Transport, event: *Transport_Event) -> bool {
    spy := cast(*Net_Spy) t.data;
    if !spy.inner.poll(*spy.inner, event) return false;

    if event.kind == .PACKET {
        copy: [..] u8;
        for event.data array_add(*copy, it);
        array_add(*spy.packets, copy);
    }

    return true;
}

net_spy :: (inner: Transport) -> *Transport {
    spy := New(Net_Spy);
    spy.inner = inner;

    t := New(Transport);
    t.name = "spy";
    t.data = spy;
    t.max_packet = inner.max_packet;
    t.send = (t: *Transport, peer: Peer, bytes: [] u8) {
        spy := cast(*Net_Spy) t.data;
        spy.inner.send(*spy.inner, peer, bytes);
    };

    t.poll = net_spy_poll;
    t.connect = (t: *Transport, address: string) -> Peer {
        spy := cast(*Net_Spy) t.data;
        return spy.inner.connect(*spy.inner, address);
    };

    t.disconnect = (t: *Transport, peer: Peer) {};
    t.close = (t: *Transport) {
        spy := cast(*Net_Spy) t.data;
        close(*spy.inner);
    };

    return t;
}

net_spy_free :: (t: *Transport) {
    spy := cast(*Net_Spy) t.data;
    for spy.packets array_free(it);

    array_free(spy.packets);
    free(spy);
    free(t);
}

spawn_for_wire :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{ position = Vec3.{ 3, 0, 0 } }, Net_Health.{ hp = 55.5, armor = -4 }, Net_Score.{ points = 1 << 40, name = "ada" }, Networked.{ owner = client });
}

what_net_puts_on_the_wire_is_protobuf_of_the_generated_schema :: (t: *Test) {
    rig := net_rig(11, .{ latency = 0.02 }, .{ on_client_connected = spawn_for_wire });

    defer net_rig_free(rig);

    // A client whose incoming datagrams we keep.
    transport := net_spy(loopback_client(rig.network, "spy"));

    defer net_spy_free(transport);
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    net := net_join(game, "server", .{ transport = transport, seed = 99 });

    defer net_close(net);

    for 1..90 {
        loopback_advance(rig.network, rig.dt);
        tick(rig.server.game, cast(float) rig.dt);
        tick(game, cast(float) rig.dt);
    }

    assert(net.state == .CONNECTED);
    spy := cast(*Net_Spy) transport.data;

    assert(spy.packets.count > 10);

    // The wire id of a component is its place among the replicated ones, sorted by name, plus one; other tests in
    // the process may have registered replicated components of their own.
    health_id := cast(u32) (schema_index(*net.schema, component_id(Net_Health)) + 1);
    score_id := cast(u32) (schema_index(*net.schema, component_id(Net_Score)) + 1);

    assert(health_id != 0 && score_id != 0);

    // Replay the datagrams through a connection of our own to get at the messages.
    conn: Conn;

    conn_init(*conn, 1200);
    defer conn_free(*conn);

    spawns := 0;
    snapshots := 0;
    updates_with_health := 0;

    for packet: spy.packets {
        if packet.count && (packet[0] & 0x7F) != cast(u8) Packet_Kind.DATA continue;

        conn_receive(*conn, 1, packet);

        for m: conn.inbox {
            bytes := message_bytes(*conn, m);
            body := bytes_view(bytes, 1, bytes.count - 1);

            if bytes[0] == cast(u8) Message_Kind.SPAWN {
                spawn, error := Proto.decode(Env.Spawn, body);

                defer Proto.free_protobuf(*spawn);
                assert(error.kind == .NONE);
                assert(spawn.net_id != 0 && spawn.owner == 1 && spawn.components.count == 3, "spawn with % components", spawn.components.count);

                // A component decodes as the generated type of its name.
                health_bytes: [] u8;
                for c: spawn.components if c.component == health_id health_bytes = c.data;

                health, health_error := Proto.decode(Net_Wire.Net_Health, health_bytes);

                defer Proto.free_protobuf(*health);
                assert(health_error.kind == .NONE && health.hp == 55.5 && health.armor == -4);

                score_bytes: [] u8;
                for c: spawn.components if c.component == score_id score_bytes = c.data;

                score, score_error := Proto.decode(Net_Wire.Net_Score, score_bytes);

                defer Proto.free_protobuf(*score);
                assert(score_error.kind == .NONE && score.points == 1 << 40 && score.name == "ada");
                spawns += 1;
            } else if bytes[0] == cast(u8) Message_Kind.SNAPSHOT {
                snapshot, error := Proto.decode(Env.Snapshot, body);

                defer Proto.free_protobuf(*snapshot);
                assert(error.kind == .NONE && snapshot.tick > 0 && snapshot.sequence > 0);
                snapshots += 1;

                for e: snapshot.entities {
                    assert(e.net_id != 0);
                    for c: e.components if c.component == health_id updates_with_health += 1;
                }
            }
        }

        clear_inbox(*conn);
    }

    assert(spawns >= 1 && snapshots >= 10);
    assert(updates_with_health >= 1);
} @test
