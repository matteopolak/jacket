#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

// Lets everything in temporary storage go, as a program's frame loop does, and writes over it.
net_spoil_temporary_storage :: () {
    size :: 1024 * 1024;

    reset_temporary_storage();
    memset(talloc(size), 0xDD, size);
    reset_temporary_storage();
}

Net_Note :: struct {
    text: string;
}

// What the callbacks below keep, each allocated in the frame it arrived in.
net_kept_notes: [..] string;

net_keep_note :: (game: *Game, sender: u32, message: *Net_Note) {
    array_add(*net_kept_notes, copy_string(message.text));
}

// The components no other entity has, so the world makes a new table while the client joins.
net_spawn_while_joining :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{ position = Vec3.{ 1, 2, 3 } }, Net_Health.{ hp = 42 }, Name.{ text = "player" }, Networked.{ owner = client });
}

net_names_kept: [..] string;

net_keep_name_when_connected :: (net: *Net) {
    array_add(*net_names_kept, copy_string("connected"));
}

nothing_net_keeps_lives_in_temporary_storage :: (t: *Test) {
    rig := net_rig(21, .{ latency = 0.03, loss = 0.1 }, .{ timeout = 1, on_client_connected = net_spawn_while_joining });

    defer net_rig_free(rig);

    rpc_register(rig.server.net, "note", Net_Note, net_keep_note);

    for 1..2 {
        client := net_rig_client(rig, .{ timeout = 1, on_connected = net_keep_name_when_connected });
        rpc_register(client.net, "note", Net_Note, net_keep_note);
    }

    run :: (rig: *Net_Rig, frames: s64) {
        for 1..frames {
            net_rig_step(rig);
            net_spoil_temporary_storage();
        }
    }

    check :: (rig: *Net_Rig) {
        assert(rig.server.net.clients.count == 2);

        for rig.clients {
            assert(it.net.state == .CONNECTED && net_remote_count(it.net) == 2, "client % is % with % entities", it_index, it.net.state,
                   net_remote_count(it.net));
            assert(get(*it.game.world, it.net.predicted_entity, Net_Health).hp == 42);
        }

        players := 0;

        for view: query(*rig.server.game.world, .[Networked, Net_Health, Name]) {
            for column(view, Name) if it.text == "player" players += 1;
        }

        assert(players == 2, "% players", players);
    }

    run(rig, 120);
    check(rig);

    for 0..19 {
        rpc_send(rig.clients[0].net, "note", Net_Note.{ "to the server" });
        rpc_send(rig.server.net, "note", Net_Note.{ "to the clients" }, RPC_ALL);
        run(rig, 1);
    }

    run(rig, 120);
    check(rig);
    assert(net_kept_notes.count == 60, "% notes", net_kept_notes.count);
    for net_kept_notes assert(it == "to the server" || it == "to the clients", "a note reads '%'", it);

    // A client that comes back starts its streams over.
    client := rig.clients[0];

    loopback_kill(*client.transport);
    run(rig, 120);
    client.transport = loopback_client(rig.network, "returning");
    net_reconnect(client.net, *client.transport);
    run(rig, 240);

    assert(client.net.resumed);
    check(rig);
    assert(net_names_kept.count == 3);
    for net_names_kept assert(it == "connected", "a name reads '%'", it);

    for *list: ([..] string).[net_kept_notes, net_names_kept] {
        for list.* free(it.data);
        array_free(list.*);
    }
} @test

a_net_keeps_its_own_copy_of_the_names_in_its_config :: (t: *Test) {
    rig := net_rig(22, .{}, .{ session_name = tprint("session %", 1), map = tprint("map %", 2) });

    defer net_rig_free(rig);

    net_rig_client(rig, .{ name = tprint("player %", 3) });
    net_spoil_temporary_storage();
    net_rig_run(rig, 10);

    assert(rig.server.net.clients[0].name == "player 3");
    assert(rig.server.net.config.session_name == "session 1" && rig.server.net.config.map == "map 2");
} @test

// What one frame of `net_use_temporary_storage` takes.
NET_FRAME_SCRATCH :: 100_000;

Net_Loop_Check :: struct {
    most: s64; // the bytes temporary storage held at the start of a frame
    frames: s64;
}

net_use_temporary_storage :: (game: *Game) {
    check := cast(*Net_Loop_Check) game.user_data;

    check.frames += 1;
    check.most = max(check.most, context.temporary_storage.total_bytes_occupied);
    // The callers below make the title in temporary storage, before the loop: that stays.
    assert(game.options.title == "title 7", "the title reads '%'", game.options.title);
    memset(talloc(NET_FRAME_SCRATCH), 0xDD, NET_FRAME_SCRATCH);
}

net_loop_setup :: (game: *Game) {
    game.user_data = New(Net_Loop_Check);

    add_system(game, "scratch", .UPDATE, net_use_temporary_storage);
    add_system(game, "check", .SHUTDOWN, (game: *Game) {
        check := cast(*Net_Loop_Check) game.user_data;

        assert(check.frames == 50 && check.most < 2 * NET_FRAME_SCRATCH, "% bytes after % frames", check.most, check.frames);
        free(check);
    });
}

a_game_loop_lets_each_frames_temporary_storage_go :: (t: *Test) {
    assert(run_game(.{ window = false, title = tprint("title %", 7), threads = 0, frame_limit = 50 }, net_loop_setup));
} @test

a_dedicated_servers_loop_lets_each_frames_temporary_storage_go :: (t: *Test) {
    network := loopback_network(23);

    defer free_loopback(network);

    transport := loopback_listen(network, "server");
    ok := run_dedicated_server(.{ title = tprint("title %", 7), threads = 0, frame_limit = 50 }, (game: *Game, net: *Net) {
        net_loop_setup(game);
    }, .{ transport = *transport }, pace = false);

    assert(ok);
} @test
