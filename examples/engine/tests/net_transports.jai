#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import "String";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";
Net_Http :: #import "Extensions/Http";
Net_Io :: #import "Extensions/Io";

net_transport_spawn :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{ position = Vec3.{ 4, 5, 6 } }, Net_Health.{ hp = 77 }, Networked.{ owner = client });
}

// Steps a server and client game until the client holds the server's entity or the frame budget (a count, never wall time) runs out. Returns the frame it settled on, or -1.
net_transport_run :: (server: *Net, client: *Net, frames: s64) -> s64 {
    for frame: 1..frames {
        tick(server.game, 1.0 / 60);
        tick(client.game, 1.0 / 60);

        if client.state == .CONNECTED && net_remote_count(client) == 1 {
            // Let a few more snapshots land so values settle.
            for 1..20 {
                tick(server.game, 1.0 / 60);
                tick(client.game, 1.0 / 60);
            }

            return frame;
        }
    }

    return -1;
}

a_client_joins_and_replicates_over_real_udp_on_127_0_0_1 :: (t: *Test) {
    net_replicate(Net_Health, Net_Score);
    server_game := create_game(.{ window = false, threads = 0 });
    client_game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(server_game);
    defer destroy_game(client_game);

    server := net_host(server_game, .{ bind_address = "127.0.0.1", port = 0, on_client_connected = net_transport_spawn, seed = 5 });
    port := udp_port(server.transport);

    assert(port != 0, "server bound no port");

    client := net_join(client_game, tprint("127.0.0.1:%", port), .{ seed = 6 });

    assert(client.transport != null && client.transport.name == "udp");

    // One poll per frame is enough on loopback; the bound only guards against a hang.
    frames := net_transport_run(server, client, 3000);

    assert(frames > 0, "never replicated, state %", client.state);

    entity := net_remote_entity(client, net_id_of(server_game, net_entity_of(server, client.client_id)));

    assert(entity != NO_ENTITY);
    health := get(*client_game.world, entity, Net_Health);

    assert(health && health.hp == 77, "health did not arrive");
    assert(net_stats(client).packets_acked > 0);
    report := net_report(server);

    assert(find_index_from_left(report, "up rtt") >= 0, "report: %", report);

    net_close(client);
    net_close(server);
} @test

a_client_joins_and_replicates_over_websocket_in_process :: (t: *Test) {
    Net_Io.io_run(() {
        net_replicate(Net_Health, Net_Score);
        server_game := create_game(.{ window = false, threads = 0 });
        client_game := create_game(.{ window = false, threads = 0 });

        defer destroy_game(server_game);
        defer destroy_game(client_game);

        listener := websocket_server();
        http := Net_Http.test_client(websocket_app(listener));
        server := net_host(server_game, .{ transport = listener, on_client_connected = net_transport_spawn, seed = 7 });

        client_transport := websocket_client(http);
        client := net_join(client_game, "ws://localhost/net", .{ transport = client_transport, seed = 8 });

        frames := net_transport_run(server, client, 3000);

        assert(frames > 0, "never replicated, state %", client.state);

        entity := net_remote_entity(client, net_id_of(server_game, net_entity_of(server, client.client_id)));
        health := get(*client_game.world, entity, Net_Health);

        assert(health && health.hp == 77);
        assert(client_transport.reliable);

        net_close(client);
        net_close(server);
        close(client_transport);
        free(client_transport);
        close(listener);
        Net_Http.free(http);
        free(listener);
    });
} @test

a_client_joins_over_a_real_websocket_socket_on_127_0_0_1 :: (t: *Test) {
    Net_Io.io_run(() {
        net_replicate(Net_Health, Net_Score);
        server_game := create_game(.{ window = false, threads = 0 });
        client_game := create_game(.{ window = false, threads = 0 });

        defer destroy_game(server_game);
        defer destroy_game(client_game);

        listener := websocket_server();

        assert(websocket_serve(listener, "127.0.0.1:0"), "cannot listen");
        url := websocket_url(listener);

        assert(url.count > 7);
        server := net_host(server_game, .{ transport = listener, on_client_connected = net_transport_spawn, seed = 9 });

        // http://host:port becomes ws://host:port/net
        address := tprint("ws://%/net", slice(url, 7, url.count - 7));
        client_transport := websocket_client();
        client := net_join(client_game, address, .{ transport = client_transport, seed = 10 });

        // Sockets complete in the background: each frame yields to the connection fibers, so the kernel
        // delivers without any sleeping. The bound counts frames.
        frames: s64 = -1;

        for frame: 1..5000 {
            tick(server_game, 1.0 / 60);
            tick(client_game, 1.0 / 60);
            Net_Io.yield();

            if client.state == .CONNECTED && net_remote_count(client) == 1 {
                frames = frame;
                break;
            }
        }

        assert(frames > 0, "never replicated, state %", client.state);

        net_close(client);
        net_close(server);
        close(client_transport);
        free(client_transport);
        close(listener);
        free(listener);
    });
} @test

net_dedicated_ticks: s64;

net_dedicated_setup :: (game: *Game, net: *Net) {
    spawn_with(*game.world, Transform.{ position = Vec3.{ 1, 0, 0 } }, Net_Health.{ hp = 9 }, Networked.{});
    add_system(game, "count", .UPDATE, (game: *Game) {
        net_dedicated_ticks += 1;
    });
}

a_dedicated_server_runs_headless_for_a_frame_budget :: (t: *Test) {
    net_dedicated_ticks = 0;
    ok := run_dedicated_server(.{ frame_limit = 30, threads = 0 }, net_dedicated_setup, .{ bind_address = "127.0.0.1", port = 0 }, pace = false);
    assert(ok && net_dedicated_ticks == 30, "ran % frames", net_dedicated_ticks);
} @test
