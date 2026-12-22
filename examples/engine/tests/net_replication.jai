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
