#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

net_spawn_things :: (game: *Game, count: s64) -> [..] Entity {
    list: [..] Entity;

    for i: 0..count - 1 {
        e := spawn_with(*game.world, Transform.{ position = Vec3.{ cast(float) i, 0, 0 } },
            Net_Health.{ hp = 10 + cast(float) i }, Net_Score.{ points = 100 * i, name = "thing" }, Net_Secret.{ code = 7 }, Networked.{});
        array_add(*list, e);
    }

    return list;
}

entities_and_components_reach_every_client :: (t: *Test) {
    rig := net_rig(1, .{ latency = 0.04, jitter = 0.01, loss = 0.05 });

    defer net_rig_free(rig);
    server := rig.server.game;

    for 1..3 net_rig_client(rig);

    things := net_spawn_things(server, 5);

    defer array_free(things);

    net_rig_run(rig, 120);

    for client: rig.clients {
        assert(client.net.state == .CONNECTED, "client not connected");
        assert(net_remote_count(client.net) == 5, "client sees % entities", net_remote_count(client.net));
    }

    // Values and structure arrive; the unreplicated component does not.
    for client: rig.clients {
        for e, i: things {
            id := net_id_of(server, e);

            assert(id != 0);
            copy := net_remote_entity(client.net, id);

            assert(alive(*client.game.world, copy));

            health := get(*client.game.world, copy, Net_Health);
            score := get(*client.game.world, copy, Net_Score);

            assert(health != null && health.hp == 10 + cast(float) i);
            assert(score != null && score.points == 100 * i && score.name == "thing");
            assert(get(*client.game.world, copy, Net_Secret) == null, "a component that is not replicated was sent");
            assert(get(*client.game.world, copy, Networked).id == id);
        }
    }

    // A change on the server follows.
    get(*server.world, things[2], Net_Health).hp = 77;
    get(*server.world, things[3], Net_Score).points = -5;
    net_rig_run(rig, 60);

    for client: rig.clients {
        copy := net_remote_entity(client.net, net_id_of(server, things[2]));
        assert(get(*client.game.world, copy, Net_Health).hp == 77);
        copy = net_remote_entity(client.net, net_id_of(server, things[3]));
        assert(get(*client.game.world, copy, Net_Score).points == -5);
    }

    // A despawn follows too.
    despawn(*server.world, things[1]);
    net_rig_run(rig, 60);
    for client: rig.clients assert(net_remote_count(client.net) == 4);
} @test

Net_Look :: struct @Replicated {
    paint: Material_Handle;
    trim: [2] Material_Handle;
}

Net_Paint :: struct {
    material: Material_Handle;
}

// Each side loads its assets in an order of its own, so their handles differ.
net_paint_game :: (game: *Game, names: ..string) {
    for names add_material(*game.assets, .{}, it);
}

painted_by_rpc: string;

assets_arrive_as_the_assets_with_the_same_names :: (t: *Test) {
    net_replicate(Net_Look);

    rig := net_rig(1, .{ latency = 0.02 });

    defer net_rig_free(rig);
    client := net_rig_client(rig);
    server := rig.server.game;

    net_paint_game(server, "red", "green", "blue");
    net_paint_game(client.game, "blue", "red", "green");

    red := find(*server.assets.materials, "red");
    green := find(*server.assets.materials, "green");
    blue := find(*server.assets.materials, "blue");
    thing := spawn_with(*server.world, Transform.{}, Net_Look.{ paint = red, trim = .[green, .{}] }, Networked.{});

    net_rig_run(rig, 60);

    copy := net_remote_entity(client.net, net_id_of(server, thing));

    expect_look(client.game, copy, "red", "green", "");

    get(*server.world, thing, Net_Look).paint = blue;
    net_rig_run(rig, 60);
    expect_look(client.game, copy, "blue", "green", "");

    // An asset the client does not have yet is waited for.
    add_material(*server.assets, .{}, "gold");
    get(*server.world, thing, Net_Look).paint = find(*server.assets.materials, "gold");
    net_rig_run(rig, 60);
    expect_look(client.game, copy, "gold", "green", "");
    waiting := get(*client.game.world, copy, Net_Look).paint;

    expect(get(*client.game.assets.materials, waiting) == null);
    add_material(*client.game.assets, .{}, "gold");
    expect(get(*client.game.assets.materials, waiting) != null);

    // An RPC carries the name too.
    handler :: (game: *Game, sender: u32, message: *Net_Paint) {
        painted_by_rpc = name_of(*game.assets.materials, message.material);
    }

    rpc_register(rig.server.net, "paint", Net_Paint, handler);
    rpc_register(client.net, "paint", Net_Paint, handler);
    rpc_send(client.net, "paint", Net_Paint.{ find(*client.game.assets.materials, "green") });
    net_rig_run(rig, 30);
    expect(painted_by_rpc == "green", painted_by_rpc);
} @test

expect_look :: (game: *Game, e: Entity, paint: string, first: string, second: string, loc := #caller_location) {
    look := get(*game.world, e, Net_Look);

    assert(look != null, "no look", loc = loc);

    materials := *game.assets.materials;
    seen := tprint("%, %, %", name_of(materials, look.paint), name_of(materials, look.trim[0]), name_of(materials, look.trim[1]));
    wanted := tprint("%, %, %", paint, first, second);

    assert(seen == wanted, "the client shows %, not %", seen, wanted, loc = loc);
}

Net_Follow :: struct @Replicated {
    target: Entity;
}

entity_references_in_components_reach_the_client :: (t: *Test) {
    net_replicate(Net_Follow);

    rig := net_rig(2, .{ latency = 0.02 });

    defer net_rig_free(rig);
    client := net_rig_client(rig);
    server := rig.server.game;

    leader := spawn_with(*server.world, Transform.{}, Networked.{});
    other := spawn_with(*server.world, Transform.{}, Networked.{});
    follower := spawn_with(*server.world, Transform.{}, Net_Follow.{ leader }, Networked.{});

    net_rig_run(rig, 60);

    copy := net_remote_entity(client.net, net_id_of(server, follower));

    expect(get(*client.game.world, copy, Net_Follow).target == net_remote_entity(client.net, net_id_of(server, leader)));

    // A change travels in a snapshot.
    get(*server.world, follower, Net_Follow).target = other;
    net_rig_run(rig, 60);
    expect(get(*client.game.world, copy, Net_Follow).target == net_remote_entity(client.net, net_id_of(server, other)));
} @test

// A client can hold a reference long before it has the target, which may be out of its sight.
net_follow_player :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{}, Networked.{ owner = client });
}

// Moves the entity that holds the reference, so every snapshot is a delta against a fresh baseline.
net_follow_move :: (game: *Game) {
    for view: query(*game.world, .[Net_Follow, Transform]) {
        for *column(view, Transform) it.position.y = sin(cast(float) game.time.tick * 0.2);
    }
}

entity_references_are_filled_in_when_the_target_arrives :: (t: *Test) {
    net_replicate(Net_Follow);

    rig := net_rig(3, .{ latency = 0.02 }, .{ on_client_connected = net_follow_player });

    defer net_rig_free(rig);
    client := net_rig_client(rig);
    server := rig.server.game;

    add_system(server, "move the follower", .FIXED_UPDATE, net_follow_move);

    follower := spawn_with(*server.world, Transform.{}, Net_Follow.{}, Networked.{});
    leader := spawn_with(*server.world, Transform.{ position = Vec3.{ 400, 0, 0 } }, Networked.{});

    get(*server.world, follower, Net_Follow).target = leader;
    net_rig_run(rig, 60);

    copy := net_remote_entity(client.net, net_id_of(server, follower));

    expect(net_remote(client.net, net_id_of(server, leader)) == null);
    expect(get(*client.game.world, copy, Net_Follow).target == NO_ENTITY);

    // The target comes into sight; the follower itself does not change.
    get(*server.world, leader, Transform).position = .{};
    net_rig_run(rig, 60);

    seen := net_remote_entity(client.net, net_id_of(server, leader));

    expect(alive(*client.game.world, seen) && get(*client.game.world, copy, Net_Follow).target == seen);

    // And out and back again, as a different local entity.
    get(*server.world, leader, Transform).position = Vec3.{ 400, 0, 0 };
    net_rig_run(rig, 60);
    expect(!alive(*client.game.world, seen));
    get(*server.world, leader, Transform).position = .{};
    net_rig_run(rig, 60);
    expect(get(*client.game.world, copy, Net_Follow).target == net_remote_entity(client.net, net_id_of(server, leader)));
} @test
