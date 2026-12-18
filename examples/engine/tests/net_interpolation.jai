#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

// Moves every networked entity along +x at 6 units per second.
net_interp_mover :: (game: *Game) {
    for view: query(*game.world, .[Networked, Transform]) {
        for *column(view, Transform) it.position.x += 6 * game.time.fixed_dt;
    }
}

// The positions in an entity's sample buffer.
net_interp_samples :: (ce: *Client_Entity) -> low: float, high: float {
    low := 1.0e9;
    high := -1.0e9;

    for 0..ce.sample_count - 1 {
        x := net_sample(ce, cast(s32) it).transform.position.x;
        low = min(low, x);
        high = max(high, x);
    }

    return low, high;
}

net_interp_run :: (conditions: Link_Conditions, seed: u64) {
    rig := net_rig(seed, conditions);

    defer net_rig_free(rig);

    client := net_rig_client(rig);

    add_system(rig.server.game, "mover", .FIXED_UPDATE, net_interp_mover);
    e := spawn_with(*rig.server.game.world, Transform.{}, Networked.{});

    net_rig_run(rig, 90);

    previous := -1.0e9;
    checked := 0;

    for 1..240 {
        net_rig_step(rig);

        id := net_id_of(rig.server.game, e);
        local := net_remote_entity(client.net, id);
        x := get(*client.game.world, local, Transform).position.x;

        // Always forward, never ahead of what the server has actually said.
        assert(x >= previous - 0.0001, "went backwards: % after %", x, previous);
        previous = x;

        ce := net_remote(client.net, id);
        low, high := net_interp_samples(ce);
        server_x := get(*rig.server.game.world, e, Transform).position.x;

        assert(x >= low - 0.0001 && x <= server_x, "x % outside the samples [%, %] or ahead of the server %", x, low, high, server_x);
        checked += 1;
    }

    assert(checked == 240 && previous > 20);
}

remote_motion_is_smooth_and_monotonic :: (t: *Test) {
    net_interp_run(.{ latency = 0.05, jitter = 0.005 }, 1);
} @test

remote_motion_survives_packet_loss :: (t: *Test) {
    net_interp_run(.{ latency = 0.05, jitter = 0.01, loss = 0.15 }, 2);
} @test

interpolated_positions_lie_between_received_snapshots :: (t: *Test) {
    rig := net_rig(3, .{ latency = 0.03 });

    defer net_rig_free(rig);

    client := net_rig_client(rig);

    add_system(rig.server.game, "mover", .FIXED_UPDATE, net_interp_mover);
    e := spawn_with(*rig.server.game.world, Transform.{}, Networked.{});

    net_rig_run(rig, 90);

    id := net_id_of(rig.server.game, e);
    inside := 0;
    strictly_between := 0;

    for 1..120 {
        net_rig_step(rig);
        ce := net_remote(client.net, id);
        x := get(*client.game.world, ce.entity, Transform).position.x;
        low, high := net_interp_samples(ce);

        if x >= low - 0.0001 && x <= high + 0.0001 inside += 1;
        if x > low + 0.001 && x < high - 0.001 strictly_between += 1;
    }

    // With no loss the render time sits between two samples essentially always, and
    // most of the time strictly inside the span (not on a snapshot).
    assert(inside >= 118, "only % of 120 frames were within the buffered snapshots", inside);
    assert(strictly_between > 60, "only % frames were interpolated between two snapshots", strictly_between);
} @test
