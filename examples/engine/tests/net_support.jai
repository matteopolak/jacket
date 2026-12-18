// Shared by the net_* tests: a server and clients in one process over a simulated network.

#import "Basic";
#import "Extensions/Linear";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

Net_Health :: struct @Replicated {
    hp: float = 100;
    armor: s32;
}

Net_Score :: struct @Replicated {
    points: s64;
    name: string;
}

// Not replicated: must never reach a client.
Net_Secret :: struct {
    code: s32;
}

// One game and its connection.
Net_Rig_Peer :: struct {
    game: *Game;
    net: *Net;
    transport: Transport;
}

Net_Rig :: struct {
    network: *Loopback_Network;
    server: Net_Rig_Peer;
    clients: [..] *Net_Rig_Peer;
    dt: float64 = 1.0 / 60;
    frames: s64;
}

// A server listening as "server" on a network with the given conditions for every link.
net_rig :: (seed: u64, conditions: Link_Conditions, config := Net_Config.{}) -> *Net_Rig {
    // Both ends must know the replicated components before they connect (see `net_replicate`).
    net_replicate(Net_Health, Net_Score);

    rig := New(Net_Rig);
    rig.network = loopback_network(seed);
    rig.network.default_conditions = conditions;

    rig.server.game = create_game(.{ window = false, threads = 0 });
    rig.server.transport = loopback_listen(rig.network, "server");

    cfg := config;
    cfg.transport = *rig.server.transport;
    cfg.seed = seed;
    rig.server.net = net_host(rig.server.game, cfg);

    return rig;
}

// Adds a client and starts it joining.
net_rig_client :: (rig: *Net_Rig, config := Net_Config.{}) -> *Net_Rig_Peer {
    peer := New(Net_Rig_Peer);
    peer.game = create_game(.{ window = false, threads = 0 });
    peer.transport = loopback_client(rig.network, tprint("client%", rig.clients.count + 1));

    cfg := config;
    cfg.transport = *peer.transport;
    cfg.seed = rig.server.net.config.seed + cast(u64) rig.clients.count + 1;
    peer.net = net_join(peer.game, "server", cfg);
    array_add(*rig.clients, peer);

    return peer;
}

// Advances everything one frame: the network clock, then the server, then each client.
net_rig_step :: (rig: *Net_Rig) {
    loopback_advance(rig.network, rig.dt);
    tick(rig.server.game, cast(float) rig.dt);
    for rig.clients tick(it.game, cast(float) rig.dt);
    rig.frames += 1;
}

net_rig_run :: (rig: *Net_Rig, frames: s64) {
    for 1..frames net_rig_step(rig);
}

net_rig_free :: (rig: *Net_Rig) {
    for rig.clients {
        net_close(it.net);
        destroy_game(it.game);
        close(*it.transport);
        free(it);
    }

    net_close(rig.server.net);
    destroy_game(rig.server.game);
    close(*rig.server.transport);
    array_free(rig.clients);
    free_loopback(rig.network);
    free(rig);
}

// How many replicated entities a client holds.
net_remote_count :: (net: *Net) -> s64 {
    total: s64;
    for net.remote if it.id != 0 total += 1;
    return total;
}

// The entity with this server id on a client.
net_remote_entity :: (net: *Net, id: u32) -> Entity {
    for net.remote if it.id == id return it.entity;
    return NO_ENTITY;
}

net_move_player :: (game: *Game, e: Entity, command: *Input_Command) {
    t := get(*game.world, e, Transform);
    if !t return;
    t.position += Vec3.{ command.move.x, 0, command.move.y } * 5 * game.time.fixed_dt;
}
