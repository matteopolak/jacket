#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

// What the scripted player does this frame.
net_pred_input: Input_Command;

net_pred_sample :: (game: *Game, command: *Input_Command) {
    command.* = net_pred_input;
}

net_pred_spawn_player :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{}, Net_Health.{}, Networked.{ owner = client });
}

// A server and one predicting client 50 ms away (a 100 ms round trip), with the player spawned.
net_pred_rig :: (seed: u64) -> *Net_Rig, *Net_Rig_Peer {
    rig := net_rig(seed, .{ latency = 0.05 }, .{ on_client_connected = net_pred_spawn_player });

    net_predict(rig.server.net, net_move_player);

    client := net_rig_client(rig);

    net_predict(client.net, net_move_player);
    net_input(client.net, net_pred_sample);
    net_pred_input = .{};
    net_rig_run(rig, 60);

    return rig, client;
}

client_position :: (client: *Net_Rig_Peer) -> Vec3 {
    return get(*client.game.world, client.net.predicted_entity, Transform).position;
}

server_position :: (rig: *Net_Rig, client: *Net_Rig_Peer) -> Vec3 {
    e := net_entity_of(rig.server.net, client.net.client_id);
    return get(*rig.server.game.world, e, Transform).position;
}

local_movement_is_immediate_and_matches_the_server :: (t: *Test) {
    rig, client := net_pred_rig(1);

    defer net_rig_free(rig);

    assert(client.net.state == .CONNECTED && client.net.predicted_id != 0, "player did not arrive");
    start := client_position(client);

    // The very first frame with input already moves the local player.
    net_pred_input.move = .{ 1, 0 };
    net_rig_step(rig);
    moved := client_position(client).x - start.x;

    assert(approx_equal(moved, 5.0 / 60, 0.001), "moved % in one frame", moved);

    // The server is behind by the round trip, but ends up in the same place.
    net_rig_run(rig, 119);
    assert(client_position(client).x > 9.5, "client at %", client_position(client).x);
    server_now := server_position(rig, client).x;

    assert(server_now < client_position(client).x - 0.3, "the server should lag the prediction");

    net_pred_input = .{};
    net_rig_run(rig, 60);

    server := server_position(rig, client);
    local := client_position(client);

    assert(length(server - local) < 0.01, "server % client %", server, local);
    assert(client.net.corrections <= 2, "unneeded corrections: %", client.net.corrections);
} @test

net_pred_teleport :: (game: *Game) {
    for view: query(*game.world, .[Networked, Transform]) {
        for *column(view, Transform) it.position.x += 10;
    }
}

a_server_side_correction_is_applied_on_the_client :: (t: *Test) {
    rig, client := net_pred_rig(2);

    defer net_rig_free(rig);

    net_pred_input.move = .{ 0, 1 };
    net_rig_run(rig, 30);
    before := client.net.corrections;

    // The server moves the player by itself, once (a knock-back, a teleporter).
    net_pred_teleport(rig.server.game);
    net_rig_run(rig, 60);

    assert(client.net.corrections > before, "the client never noticed");
    assert(client_position(client).x > 9, "the client did not take the teleport");

    // Once the player stops, client and server agree again.
    net_pred_input = .{};
    net_rig_run(rig, 60);
    server := server_position(rig, client);
    local := client_position(client);

    assert(length(server - local) < 0.01, "server % client %", server, local);
} @test
