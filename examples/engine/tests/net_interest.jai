#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

// Player 1 stands near the origin, player 2 far from it but within sight.
net_interest_spawn :: (net: *Net, client: u32) {
    x: float = ifx client == 1 then 2.0 else 52.0;
    spawn_with(*net.game.world, Transform.{ position = Vec3.{ x, 0, 0 } }, Networked.{ owner = client });
}

// Wobbles every unowned networked entity so it changes in every snapshot.
net_interest_wobble :: (game: *Game) {
    for view: query(*game.world, .[Networked, Transform]) {
        networked := column(view, Networked);

        for *column(view, Transform) {
            if networked[it_index].owner != 0 continue;
            it.position.y = sin(cast(float) game.time.tick * 0.2);
        }
    }
}

far_clients_hear_less_about_a_distant_entity :: (t: *Test) {
    rig := net_rig(1, .{ latency = 0.02 }, .{ on_client_connected = net_interest_spawn, snapshot_hz = 30 });

    defer net_rig_free(rig);

    near := net_rig_client(rig);
    far := net_rig_client(rig);

    add_system(rig.server.game, "wobble", .FIXED_UPDATE, net_interest_wobble);

    // Near player 1 (2 units), far from player 2 (about 28 units away: past `near_radius`, within sight).
    watched := spawn_with(*rig.server.game.world, Transform.{ position = Vec3.{ 0, 0, 0 } }, Networked.{});
    // Out of sight for both: 400 units away.
    remote := spawn_with(*rig.server.game.world, Transform.{ position = Vec3.{ 400, 0, 0 } }, Networked.{});
    // Visible to everyone wherever they stand.
    beacon := spawn_with(*rig.server.game.world, Transform.{ position = Vec3.{ -900, 0, 0 } }, Networked.{}, Always_Relevant.{});

    net_rig_run(rig, 60);

    id := net_id_of(rig.server.game, watched);
    near_start := net_remote(near.net, id).updates;
    far_start := net_remote(far.net, id).updates;

    net_rig_run(rig, 300);

    near_updates := net_remote(near.net, id).updates - near_start;
    far_updates := net_remote(far.net, id).updates - far_start;

    assert(near_updates >= 100, "near client got only % updates", near_updates);
    assert(far_updates > 0 && far_updates * 2 < near_updates, "near % far %", near_updates, far_updates);

    // The far entity never reached either of them; the beacon reached both.
    for peer: rig.clients {
        assert(net_remote(peer.net, net_id_of(rig.server.game, remote)) == null, "an entity out of range was sent");
        assert(net_remote(peer.net, net_id_of(rig.server.game, beacon)) != null, "an always relevant entity is missing");
    }

    assert(rig.server.net.clients[0].conn.stats.entities_sent > rig.server.net.clients[1].conn.stats.entities_sent);
} @test

net_interest_many :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{}, Networked.{ owner = client });
}

the_bandwidth_budget_is_respected_and_nothing_starves :: (t: *Test) {
    budget :: 500;
    rig := net_rig(4, .{ latency = 0.02 }, .{ on_client_connected = net_interest_many, bandwidth_budget = budget, snapshot_hz = 30 });

    defer net_rig_free(rig);

    client := net_rig_client(rig);

    add_system(rig.server.game, "wobble", .FIXED_UPDATE, net_interest_wobble);

    // A grid of ten by twelve.
    for 0..119 {
        row := it / 10;
        spawn_with(*rig.server.game.world, Transform.{ position = Vec3.{ cast(float) (it % 10), 0, cast(float) row } }, Networked.{});
    }

    net_rig_run(rig, 400);

    stats := net_client_stats(rig.server.net, 1);

    assert(stats.snapshots_sent > 100);
    assert(stats.max_snapshot_bytes <= budget, "a snapshot had % bytes (budget %)", stats.max_snapshot_bytes, budget);

    // Everything was spawned, and every entity kept getting updates: the priority accumulator
    // makes the entities that were left out go first next time.
    assert(net_remote_count(client.net) == 121, "client has %", net_remote_count(client.net));
    least: s64 = 1 << 40;

    for client.net.remote {
        if it.id == 0 || it.owner != 0 continue;
        least = min(least, it.updates);
    }

    assert(least > 20, "an entity was starved: % updates", least);
} @test
