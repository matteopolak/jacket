#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

Net_Chat :: struct {
    sequence: s32;
    text: string;
    scores: [3] s64;
}

// What each side's handler saw, by receiver (0 is the server).
net_chat_log: [4][..] s32;
net_chat_senders: [4][..] u32;

net_chat_handler :: (game: *Game, sender: u32, message: *Net_Chat) {
    net := net_of(game);
    me := net.client_id;

    array_add(*net_chat_log[me], message.sequence);
    array_add(*net_chat_senders[me], sender);
    assert(message.text == "hello" && message.scores[2] == cast(s64) message.sequence * 1000);
}

net_chat_reset :: () {
    for *net_chat_log array_reset(it);
    for *net_chat_senders array_reset(it);
}

reliable_rpcs_arrive_once_and_in_order_under_loss_and_reordering :: (t: *Test) {
    net_chat_reset();

    defer net_chat_reset();

    rig := net_rig(5, .{ latency = 0.04, jitter = 0.02, loss = 0.2, duplicate = 0.05, reorder = 0.2 });

    defer net_rig_free(rig);

    a := net_rig_client(rig);
    b := net_rig_client(rig);

    rpc_register(rig.server.net, "chat", Net_Chat, net_chat_handler);
    rpc_register(a.net, "chat", Net_Chat, net_chat_handler);
    rpc_register(b.net, "chat", Net_Chat, net_chat_handler);

    net_rig_run(rig, 120);
    assert(a.net.state == .CONNECTED && b.net.state == .CONNECTED);

    // Clients call the server, the server calls everyone.
    for i: 0..99 {
        rpc_send(a.net, "chat", Net_Chat.{ cast(s32) i, "hello", .[0, 0, cast(s64) i * 1000] });
        rpc_send(rig.server.net, "chat", Net_Chat.{ cast(s32) i, "hello", .[0, 0, cast(s64) i * 1000] }, RPC_ALL);
        net_rig_step(rig);
    }

    net_rig_run(rig, 400);

    for log, who: net_chat_log {
        if who == 3 continue;

        // Server (0) hears client 1's calls; clients 1 and 2 hear the server's.
        expected := who != 2;
        if who == 0 expected = true;
        if !expected continue;

        assert(log.count == 100, "receiver % got % messages", who, log.count);
        for log assert(it == cast(s32) it_index, "receiver % message % was %", who, it_index, it);
    }

    // Client 2 only hears the server's calls, from sender 0.
    assert(net_chat_log[2].count == 100);
    for net_chat_senders[2] assert(it == 0);
    for net_chat_senders[0] assert(it == a.net.client_id);

    assert(rig.network.stats.dropped > 0 && rig.network.stats.reordered > 0);
    assert(rig.server.net.clients[0].conn.stats.resends + rig.server.net.clients[1].conn.stats.resends + a.net.conn.stats.resends > 0);
} @test

a_client_rpc_to_another_client_is_relayed :: (t: *Test) {
    net_chat_reset();

    defer net_chat_reset();

    rig := net_rig(6, .{ latency = 0.02 });

    defer net_rig_free(rig);

    a := net_rig_client(rig);
    b := net_rig_client(rig);

    for peer: rig.clients rpc_register(peer.net, "chat", Net_Chat, net_chat_handler);

    rpc_register(rig.server.net, "chat", Net_Chat, net_chat_handler);

    net_rig_run(rig, 60);
    rpc_send(a.net, "chat", Net_Chat.{ 7, "hello", .[0, 0, 7000] }, b.net.client_id);
    net_rig_run(rig, 60);

    assert(net_chat_log[b.net.client_id].count == 1 && net_chat_senders[b.net.client_id][0] == a.net.client_id);
    assert(net_chat_log[0].count == 0 && net_chat_log[a.net.client_id].count == 0);
} @test

Net_Blob :: struct @Replicated {
    label: string;
    values: [64] s64;
}

net_blob_spawn :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{}, Networked.{ owner = client });
}

big_snapshots_are_fragmented_and_reassembled :: (t: *Test) {
    net_replicate(Net_Blob);
    rig := net_rig(7, .{ latency = 0.03, jitter = 0.01 }, .{ bandwidth_budget = 0, snapshot_hz = 20, on_client_connected = net_blob_spawn });

    defer net_rig_free(rig);

    client := net_rig_client(rig);

    // 30 entities of about 500 bytes each: one snapshot cannot fit a packet.
    for i: 0..29 {
        blob: Net_Blob;
        blob.label = "blob";
        for *blob.values it.* = cast(s64) (i * 1000 + it_index) * 100003;
        spawn_with(*rig.server.game.world, Transform.{}, blob, Networked.{});
    }

    net_rig_run(rig, 120);

    // Change them all at once: the update snapshot is big and must come back in one piece.
    for view: query(*rig.server.game.world, .[Net_Blob]) {
        for *column(view, Net_Blob) it.values[5] += 1;
    }

    net_rig_run(rig, 120);

    assert(net_stats(client.net).fragments_in > 0, "snapshots were never fragmented");
    assert(net_client_stats(rig.server.net, client.net.client_id).fragments_out > 0);

    checked := 0;

    for view: query(*client.game.world, .[Net_Blob]) {
        for blob: column(view, Net_Blob) {
            assert(blob.label == "blob");
            index := blob.values[0] / 100003 / 1000;
            assert(blob.values[5] == (index * 1000 + 5) * 100003 + 1, "blob % has a stale value", index);
            checked += 1;
        }
    }

    assert(checked == 30, "client has % blobs", checked);
} @test
