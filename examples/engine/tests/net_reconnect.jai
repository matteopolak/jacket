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
