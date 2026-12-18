#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

Net_Run_Result :: struct {
    wire_bytes: s64;
    wire_packets: s64;
    server_bytes: s64;
    client_bytes: [3] s64;
    state_hash: u64;
    token: [16] u8;
    corrections: s64;
}

net_det_spawn :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{}, Net_Health.{ hp = cast(float) client }, Networked.{ owner = client });
}

net_det_input :: (game: *Game, command: *Input_Command) {
    command.move = .{ sin(cast(float) game.time.tick * 0.05), cos(cast(float) game.time.tick * 0.03) };
}

net_det_mover :: (game: *Game) {
    for view: query(*game.world, .[Networked, Transform, Net_Health]) {
        healths := column(view, Net_Health);
        networked := column(view, Networked);

        for *column(view, Transform) {
            if networked[it_index].owner != 0 continue;
            it.position.x += 0.05;
            healths[it_index].hp = cast(float) (game.time.tick % 97);
        }
    }
}

// Runs one session with 3 clients and hashes everything the clients ended up with.
net_det_run :: (seed: u64) -> Net_Run_Result {
    rig := net_rig(seed, .{ latency = 0.05, jitter = 0.02, loss = 0.1, duplicate = 0.03, reorder = 0.1 }, .{ on_client_connected = net_det_spawn });

    defer net_rig_free(rig);
    net_predict(rig.server.net, net_move_player);
    add_system(rig.server.game, "mover", .FIXED_UPDATE, net_det_mover);

    for 1..3 {
        c := net_rig_client(rig);
        net_predict(c.net, net_move_player);
        net_input(c.net, net_det_input);
    }

    for 0..4 spawn_with(*rig.server.game.world, Transform.{ position = Vec3.{ cast(float) it, 0, 0 } }, Net_Health.{}, Networked.{});

    net_rig_run(rig, 400);

    result: Net_Run_Result;
    result.wire_bytes = rig.network.stats.bytes;
    result.wire_packets = rig.network.stats.sent;
    for rig.server.net.clients result.server_bytes += it.conn.stats.bytes_out;
    for rig.clients result.client_bytes[it_index] = it.net.conn.stats.bytes_out;

    result.token = net_token(rig.clients[0].net);

    hash := fnv_hash("state");

    for client: rig.clients {
        for client.net.remote {
            if it.id == 0 continue;

            id := it.id;

            hash = fnv_hash(bytes_view(.{ 4, cast(*u8) *id }, 0, 4), hash);
            transform := get(*client.game.world, it.entity, Transform).*;
            health := get(*client.game.world, it.entity, Net_Health).*;

            // Field by field: `Transform` has padding (its `Quat` is 16-aligned), which holds no state.
            hash = fnv_hash(bytes_view(.{ size_of(Vec3), cast(*u8) *transform.position }, 0, size_of(Vec3)), hash);
            hash = fnv_hash(bytes_view(.{ size_of(Quat), cast(*u8) *transform.rotation }, 0, size_of(Quat)), hash);
            hash = fnv_hash(bytes_view(.{ size_of(Vec3), cast(*u8) *transform.scale }, 0, size_of(Vec3)), hash);
            hash = fnv_hash(bytes_view(.{ size_of(Net_Health), cast(*u8) *health }, 0, size_of(Net_Health)), hash);
        }

        result.corrections += client.net.corrections;
    }

    result.state_hash = hash;

    return result;
}

the_same_seed_gives_the_same_bytes_and_the_same_state :: (t: *Test) {
    a := net_det_run(21);
    b := net_det_run(21);

    assert(a.wire_bytes == b.wire_bytes && a.wire_packets == b.wire_packets, "wire bytes % vs %", a.wire_bytes, b.wire_bytes);
    assert(a.server_bytes == b.server_bytes);
    for 0..2 assert(a.client_bytes[it] == b.client_bytes[it]);

    assert(a.state_hash == b.state_hash);
    assert(memcmp(a.token.data, b.token.data, 16) == 0);
    assert(a.corrections == b.corrections);
    assert(a.wire_bytes > 10000);

    // A different seed is a different run.
    c := net_det_run(22);

    assert(c.wire_bytes != a.wire_bytes || c.state_hash != a.state_hash);
} @test
