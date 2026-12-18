#import "Basic";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import "Extensions/Linear";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";
Lobby_Http :: #import "Extensions/Http";

net_lobby_sessions_are_created_listed_joined_and_left :: (t: *Test) {
    lobby: Lobby;

    defer lobby_free(*lobby);

    a := lobby_create(*lobby, "alpha", "10.0.0.1:7777", "forest", 2, 1000);
    b := lobby_create(*lobby, "beta", "10.0.0.2:7777", "desert", 4, 2000);

    assert(a.count == 36 && a != b, "ids are UUID text");

    all := lobby_list(*lobby, "", 2500);

    assert(all.count == 2 && all[0].name == "beta" && all[1].name == "alpha", "newest first");
    assert(lobby_list(*lobby, "forest", 2500).count == 1);
    assert(all[1].created == "1970-01-01T00:00:01Z", "created text is %", all[1].created);

    first, ok := lobby_join(*lobby, a, 2500);

    assert(ok && first.host == "10.0.0.1:7777" && first.players == 1);
    _, ok = lobby_join(*lobby, a, 2500);
    assert(ok);
    _, ok = lobby_join(*lobby, a, 2500);
    assert(!ok, "a full session refuses");

    lobby_leave(*lobby, a);
    _, ok = lobby_join(*lobby, a, 2500);
    assert(ok, "a seat came free");
    _, ok = lobby_join(*lobby, "no-such-id", 2500);
    assert(!ok);

    assert(lobby_remove(*lobby, b) && !lobby_remove(*lobby, b));
    assert(lobby_list(*lobby, "", 2500).count == 1);
} @test

net_lobby_silent_hosts_expire_and_heartbeats_keep_them :: (t: *Test) {
    lobby: Lobby;

    defer lobby_free(*lobby);
    lobby.ttl_ms = 10000;

    quiet := lobby_create(*lobby, "quiet", "a", "m", 4, 0);
    alive := lobby_create(*lobby, "alive", "b", "m", 4, 0);

    assert(lobby_heartbeat(*lobby, alive, 3, 8000));
    assert(lobby_list(*lobby, "", 9000).count == 2);
    live := lobby_list(*lobby, "", 15000);

    assert(live.count == 1 && live[0].name == "alive" && live[0].players == 3, "the quiet host expired");
    assert(!lobby_heartbeat(*lobby, quiet, 0, 15000), "expired sessions are gone");
    assert(lobby_list(*lobby, "", 40000).count == 0);
} @test

net_lobby_announces_what_a_server_hosts :: (t: *Test) {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    net := net_host(game, .{ transport = null, bind_address = "127.0.0.1", port = 0, session_name = "Arena", map = "pit", max_clients = 8 });

    defer net_close(net);

    lobby: Lobby;

    defer lobby_free(*lobby);
    id := lobby_announce(*lobby, net, "127.0.0.1:1234", 5);
    info := lobby_find(*lobby, id);

    assert(info && info.name == "Arena" && info.map == "pit" && info.max_players == 8 && info.protocol == PROTOCOL_VERSION);
} @test

net_lobby_http_service_registers_lists_joins_and_expires :: (t: *Test) {
    service: Lobby_Service;

    defer lobby_free(*service.lobby);
    app: Lobby_Http.App;

    defer Lobby_Http.free(*app);
    lobby_routes(*app, *service);
    api := Lobby_Http.test_client(*app);

    defer Lobby_Http.free(api);

    service.clock_ms = 1000;
    info, ok := lobby_client_register(api, "", .{ name = "Duel", host = "ws://h:1/net", map = "arena", max_players = 2 });

    assert(ok && info.id.count == 36 && info.players == 0 && info.map == "arena");
    id := copy_string(info.id);

    defer free(id.data);
    lobby_info_free(*info);

    _, ok = lobby_client_register(api, "", .{ name = "", host = "x" });
    assert(!ok, "an empty name is refused");

    listed, listed_ok := lobby_client_list(api, "");

    assert(listed_ok && listed.count == 1 && listed[0].name == "Duel" && listed[0].host == "ws://h:1/net");
    lobby_list_free(*listed);
    other, other_ok := lobby_client_list(api, "", "elsewhere");

    assert(other_ok && other.count == 0);
    lobby_list_free(*other);

    joined, joined_ok := lobby_client_join(api, "", id);

    assert(joined_ok && joined.players == 1 && joined.host == "ws://h:1/net");
    lobby_info_free(*joined);
    joined, joined_ok = lobby_client_join(api, "", id);
    assert(joined_ok && joined.players == 2);
    lobby_info_free(*joined);
    _, joined_ok = lobby_client_join(api, "", id);
    assert(!joined_ok, "full");

    assert(lobby_client_heartbeat(api, "", id, 1));
    assert(!lobby_client_heartbeat(api, "", "missing", 1));

    // The host goes quiet for longer than the time to live.
    service.clock_ms = 1000 + service.lobby.ttl_ms + 1;
    expired, expired_ok := lobby_client_list(api, "");

    assert(expired_ok && expired.count == 0, "expired");
    lobby_list_free(*expired);

    service.clock_ms = 100000;
    fresh, fresh_ok := lobby_client_register(api, "", .{ name = "Again", host = "h" });

    assert(fresh_ok);
    assert(lobby_client_remove(api, "", fresh.id));
    assert(!lobby_client_remove(api, "", fresh.id));
    lobby_info_free(*fresh);
} @test
