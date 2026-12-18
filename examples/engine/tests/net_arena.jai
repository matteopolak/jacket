#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";
#import,file "../games/arena/arena.jai";

// What each client does at a given step of the script (see `net_arena_script`).
net_arena_step: s64;

// The scripted players: client 1 shoots straight at client 2, then both walk to the sides while firing so that their
// balls stay in the arena and come to rest.
net_arena_script :: (game: *Game, command: *Input_Command) {
    command.* = .{};
    client := net_of(game).client_id;
    step := net_arena_step;

    if step < 120 {
        if client == 1 command.actions = 1;
    } else if step < 150 {
        command.move = ifx client == 1 then Vec2.{ 0, 1 } else Vec2.{ 0, -1 };
        command.actions = 1;
    }
}

net_arena_balls :: (game: *Game) -> [] Entity {
    result: [..] Entity;
    result.allocator = temp;
    for view: query(*game.world, .[Arena_Ball]) for entities(view) array_add(*result, it);
    return result;
}

a_server_and_two_clients_agree_on_scores_and_balls :: (t: *Test) {
    arena_register();
    rig := net_rig(21, .{ latency = 0.03, jitter = 0.005 }, arena_config(.{}));

    defer net_rig_free(rig);

    arena_setup(rig.server.game, rig.server.net);
    arena_of(rig.server.game).ball_ttl = 600;

    first := net_rig_client(rig);

    arena_setup(first.game, first.net);
    second := net_rig_client(rig);

    arena_setup(second.game, second.net);
    net_input(first.net, net_arena_script);
    net_input(second.net, net_arena_script);

    // Everyone joins and sees the two players.
    net_arena_step = 1000;
    net_rig_run(rig, 120);
    assert(first.net.state == .CONNECTED && second.net.state == .CONNECTED, "clients did not connect");
    assert(net_remote_count(first.net) == 2 && net_remote_count(second.net) == 2, "players were not replicated");

    // The script: 120 steps of shooting, 30 of walking and shooting, then everything settles.
    net_arena_step = 0;

    for 1..900 {
        net_rig_step(rig);
        net_arena_step += 1;
    }

    server := arena_of(rig.server.game);
    a := arena_of(first.game);
    b := arena_of(second.game);

    assert(server.shots >= 4, "only % shots", server.shots);
    assert(arena_points(server, 1) >= 1, "client 1 never scored");
    assert(arena_points(server, 2) == 0, "client 2 scored");

    for index: 1..2 {
        client := cast(u32) index;
        assert(arena_points(a, client) == arena_points(server, client), "client A disagrees on the score of %", client);
        assert(arena_points(b, client) == arena_points(server, client), "client B disagrees on the score of %", client);
    }

    // Balls that are still alive rest in the same place for everyone.
    balls := net_arena_balls(rig.server.game);

    assert(balls.count >= 2, "expected resting balls, found %", balls.count);
    assert(net_arena_balls(first.game).count == balls.count && net_arena_balls(second.game).count == balls.count, "ball counts differ");

    for ball: balls {
        id := net_id_of(rig.server.game, ball);
        at := get(*rig.server.game.world, ball, Transform).position;

        for peer: Net_Rig_Peer.[first.*, second.*] {
            remote := net_remote_entity(peer.net, id);
            assert(remote != NO_ENTITY, "a client lacks ball %", id);
            there := get(*peer.game.world, remote, Transform).position;
            assert(length(there - at) < 0.02, "ball % is at % on the server and % on a client", id, at, there);
        }
    }

    // The players too: client 1 stands where the server says (it predicted its own movement).
    mine := get(*first.game.world, first.net.predicted_entity, Transform).position;
    theirs := get(*rig.server.game.world, net_entity_of(rig.server.net, 1), Transform).position;

    assert(length(mine - theirs) < 0.05, "player 1 is at % locally and % on the server", mine, theirs);
} @test
