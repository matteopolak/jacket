#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

net_reconnect_spawn :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{ position = Vec3.{ 1, 2, 3 } }, Net_Health.{ hp = 42 }, Networked.{ owner = client });
}

net_reconnect_rig :: () -> *Net_Rig, *Net_Rig_Peer {
    config := Net_Config.{ timeout = 1, reconnect_grace = 3, on_client_connected = net_reconnect_spawn };
    rig := net_rig(9, .{ latency = 0.03 }, config);
    client := net_rig_client(rig, .{ timeout = 1 });

    net_rig_run(rig, 90);

    return rig, client;
}

// Cuts the client's connection like a pulled cable.
net_reconnect_drop :: (client: *Net_Rig_Peer) {
    loopback_kill(*client.transport);
}

net_reconnect_return :: (rig: *Net_Rig, client: *Net_Rig_Peer) {
    client.transport = loopback_client(rig.network, "returning");
    net_reconnect(client.net, *client.transport);
}

net_owned_count :: (game: *Game, client: u32) -> s64 {
    total: s64;
    for view: query(*game.world, .[Networked]) for column(view, Networked) if it.owner == client total += 1;
    return total;
}

a_client_that_returns_in_time_gets_its_entities_back :: (t: *Test) {
    rig, client := net_reconnect_rig();

    defer net_rig_free(rig);

    id := client.net.client_id;
    token := net_token(client.net);

    assert(id != 0 && net_owned_count(rig.server.game, id) == 1);
    player := net_entity_of(rig.server.net, id);
    player_id := net_id_of(rig.server.game, player);

    net_reconnect_drop(client);
    net_rig_run(rig, 120);

    // The server noticed, kept the player and is holding the slot.
    assert(client.net.state == .DISCONNECTED, "client state %", client.net.state);
    assert(rig.server.net.clients.count == 1 && rig.server.net.clients[0].status == .LOST);
    assert(net_owned_count(rig.server.game, id) == 1);

    // Come back on a new connection, before the grace period runs out.
    net_reconnect_return(rig, client);
    net_rig_run(rig, 120);

    assert(client.net.state == .CONNECTED && client.net.resumed, "not resumed");
    assert(client.net.client_id == id && memcmp(net_token(client.net).data, token.data, 16) == 0);
    assert(rig.server.net.clients.count == 1 && rig.server.net.clients[0].status == .CONNECTED);
    assert(net_owned_count(rig.server.game, id) == 1);

    // The same player entity came back to the client, still ours.
    assert(client.net.predicted_id == player_id, "got entity % instead of %", client.net.predicted_id, player_id);
    health := get(*client.game.world, client.net.predicted_entity, Net_Health);

    assert(health != null && health.hp == 42);
    assert(net_remote_count(client.net) == 1);
} @test

after_the_grace_period_its_entities_are_gone :: (t: *Test) {
    // The server's disconnect handler counts into this, so it must outlive the rig.
    removed := New(s64);

    defer free(removed);

    rig, client := net_reconnect_rig();

    defer net_rig_free(rig);

    id := client.net.client_id;

    assert(net_owned_count(rig.server.game, id) == 1);

    rig.server.net.config.on_client_disconnected = (net: *Net, client: u32) {
        (cast(*s64) net.game.user_data).* += 1;
    };

    rig.server.game.user_data = removed;

    net_reconnect_drop(client);

    // Timeout (1 s) plus grace (3 s).
    net_rig_run(rig, 60 * 5);

    assert(net_owned_count(rig.server.game, id) == 0, "the player is still there");
    assert(rig.server.net.clients.count == 0 && removed.* == 1);

    // Coming back now is a new player, not a resumed one.
    net_reconnect_return(rig, client);
    net_rig_run(rig, 120);

    assert(client.net.state == .CONNECTED && !client.net.resumed);
    assert(client.net.client_id != id);
    assert(net_owned_count(rig.server.game, client.net.client_id) == 1);
} @test

// Stops the client and the server from hearing each other, or lets them again.
net_reconnect_outage :: (rig: *Net_Rig, client: *Net_Rig_Peer, out: bool) {
    conditions := Link_Conditions.{ latency = 0.03, loss = ifx out then 1.0 else 0.0 };
    set_conditions(*client.transport, conditions);
    set_conditions(*rig.server.transport, conditions);
}

// Whether the client holds its player and hears of what changes on the server.
net_reconnect_is_live :: (rig: *Net_Rig, client: *Net_Rig_Peer, hp: float) -> bool {
    player := net_entity_of(rig.server.net, client.net.client_id);
    health := get(*rig.server.game.world, player, Net_Health);

    if !health return false;

    health.hp = hp;
    net_rig_run(rig, 60);

    copy := get(*client.game.world, client.net.predicted_entity, Net_Health);

    return client.net.state == .CONNECTED && net_remote_count(client.net) == 1 && copy != null && copy.hp == hp;
}

a_client_reconnects_over_the_transport_it_had :: (t: *Test) {
    // The server notices the outage with a timeout of 1, and not with 30.
    for timeout: float.[1, 30] {
        rig := net_rig(10, .{ latency = 0.03 }, .{ timeout = timeout, reconnect_grace = 30, on_client_connected = net_reconnect_spawn });

        defer net_rig_free(rig);

        client := net_rig_client(rig, .{ timeout = 1 });

        net_rig_run(rig, 90);
        assert(net_reconnect_is_live(rig, client, 7));

        id := client.net.client_id;

        for 1..2 {
            net_reconnect_outage(rig, client, true);
            net_rig_run(rig, 120);
            assert(client.net.state == .DISCONNECTED);

            net_reconnect_outage(rig, client, false);
            net_reconnect(client.net);
            net_rig_run(rig, 120);

            assert(client.net.state == .CONNECTED && client.net.resumed && client.net.client_id == id);
            assert(net_reconnect_is_live(rig, client, 10 + cast(float) it), "nothing arrives after reconnect % with a server timeout of %", it, timeout);
        }

        assert(rig.server.net.clients.count == 1 && net_owned_count(rig.server.game, id) == 1);
    }
} @test

// Runs the client alone until it has timed out.
net_reconnect_wait_for_timeout :: (rig: *Net_Rig, client: *Net_Rig_Peer) {
    for 1..120 {
        loopback_advance(rig.network, rig.dt);
        tick(client.game, cast(float) rig.dt);
    }

    assert(client.net.state == .DISCONNECTED);
}

a_client_joins_a_restarted_server :: (t: *Test) {
    rig, client := net_reconnect_rig();

    defer net_rig_free(rig);

    // Far enough for the new server's ticks to be smaller than the ones seen.
    net_rig_run(rig, 600);
    assert(net_reconnect_is_live(rig, client, 7));

    // The server process ends without a word, and another takes its place.
    config := rig.server.net.config;

    loopback_kill(*rig.server.transport);
    destroy_game(rig.server.game);
    net_reconnect_wait_for_timeout(rig, client);

    rig.server.game = create_game(.{ window = false, threads = 0 });
    rig.server.transport = loopback_listen(rig.network, "server");
    config.transport = *rig.server.transport;
    config.seed = 77;
    rig.server.net = net_host(rig.server.game, config);

    net_reconnect(client.net);
    net_rig_run(rig, 90);

    assert(client.net.state == .CONNECTED && !client.net.resumed);
    assert(net_reconnect_is_live(rig, client, 11), "nothing arrives from the new server");
    assert(client.net.last_server_tick < 300 && client.net.local_commands.count < 30, "% commands wait", client.net.local_commands.count);
} @test

late_handshake_packets_of_an_earlier_attempt_change_nothing :: (t: *Test) {
    rig, client := net_reconnect_rig();

    defer net_rig_free(rig);

    first := client.net.attempt;

    net_reconnect(client.net);
    assert(client.net.attempt > first);

    // An answer to the first attempt arrives while the second one waits for its own.
    w: Byte_Writer;
    w.data.allocator = temp;
    put_u8(*w, cast(u8) Packet_Kind.ACCEPT);

    welcome := Env.Welcome.{ client_id = 9, tick_rate = 60, attempt = first };
    for client.net.schema.components array_add(*welcome.components, .{ name = it.name, hash = it.hash },, temp);

    put_bytes(*w, Proto.encode(welcome,, temp));
    send(*rig.server.transport, rig.server.net.clients[0].peer, w.data);
    net_rig_run(rig, 60);

    assert(client.net.client_id != 9);
    assert(net_reconnect_is_live(rig, client, 7));

    // CONNECTs that were on the way: one from the first attempt, and a repeat of the one that was accepted.
    for attempt: u64.[first, client.net.attempt] {
        hello := Env.Hello.{ protocol = PROTOCOL_VERSION, schema_hash = client.net.schema.hash, name = "player", attempt = attempt };
        hello.token = .{ 16, client.net.token.bytes.data };

        reset(*w);
        put_u8(*w, cast(u8) Packet_Kind.CONNECT);
        put_bytes(*w, Proto.encode(hello,, temp));
        send(*client.transport, client.net.server_peer, w.data);

        assert(net_reconnect_is_live(rig, client, 20 + cast(float) it_index), "CONNECT % broke the connection", it_index);
    }

    assert(rig.server.net.clients.count == 1);
} @test

another_player_at_the_same_address_is_a_new_client :: (t: *Test) {
    rig, client := net_reconnect_rig();

    defer net_rig_free(rig);

    id := client.net.client_id;

    // The program ends without a word; the next one has the same address and no token.
    destroy_game(client.game);
    client.game = create_game(.{ window = false, threads = 0 });
    client.net = net_join(client.game, "server", .{ transport = *client.transport, seed = 78 });
    client.net.attempt += 1; // the test runs faster than the clock the attempts are counted by

    net_rig_run(rig, 90);

    assert(client.net.state == .CONNECTED && !client.net.resumed && client.net.client_id != id);
    assert(rig.server.net.clients.count == 1 && net_owned_count(rig.server.game, id) == 0);
    assert(net_reconnect_is_live(rig, client, 7));
} @test
