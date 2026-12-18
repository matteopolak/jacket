// Sessions and lobbies: how players find games. `Lobby` is an in-process registry (create, list, join, leave) that
// expires sessions whose host stops sending heartbeats. `lobby_routes` (lobby_http.jai) puts the same registry behind
// an HTTP API that hosts register with and clients query; `lobby_client_*` are the matching client calls.
//
// Times are Unix milliseconds. Procedures take `now_ms` explicitly (tests pass a simulated clock) and default to the
// wall clock from `Extensions/Time`. Session ids are UUIDs from `Extensions/Uuid`.

// What a client needs to know to show and join a game.
Session_Info :: struct {
    id: string;
    name: string;
    host: string; // what `net_join` takes: "ip:port" or "ws://host:port/net"
    map: string;
    players: s32;
    max_players: s32;
    protocol: s32;
    created_ms: s64;
    updated_ms: s64;
    created: string; // `created_ms` as RFC 3339 text
}

// A registry of sessions. Zero-initialised is ready to use; free it with `lobby_free`.
Lobby :: struct {
    sessions: [..] Session_Info;
    // A session nobody has heard from for this long is dropped.
    ttl_ms: s64 = 30000;
    allocator: Allocator;
}

// The wall clock in Unix milliseconds.
lobby_now_ms :: () -> s64 {
    now, error := Time.timestamp_now();
    if error.kind != .NONE return 0;
    return now.seconds * 1000 + cast(s64) (now.nanoseconds / 1000000);
}

// Registers a session and returns its id (owned by the lobby). `players` starts at 0.
lobby_create :: (lobby: *Lobby, name: string, host: string, map := "default", max_players: s32 = 16,
                 now_ms := -1) -> string {
    lobby_prepare(lobby);
    push_allocator(lobby.allocator);
    now := ifx now_ms < 0 then lobby_now_ms() else now_ms;

    uuid, error := uuid_v7();

    if error.kind != .NONE uuid = uuid_v4();

    info: Session_Info;
    info.id = format_uuid(uuid);
    info.name = copy_string(name);
    info.host = copy_string(host);
    info.map = copy_string(map);
    info.max_players = max_players;
    info.protocol = PROTOCOL_VERSION;
    info.created_ms = now;
    info.updated_ms = now;
    info.created = lobby_time_text(now);
    array_add(*lobby.sessions, info);

    return info.id;
}

// The session with this id, or null. The pointer is valid until the next change to the lobby.
lobby_find :: (lobby: *Lobby, id: string) -> *Session_Info {
    for *lobby.sessions if it.id == id return it;
    return null;
}

// The live sessions (optionally only those on `map`), newest first, in temporary storage. Expired sessions are dropped.
lobby_list :: (lobby: *Lobby, map := "", now_ms := -1) -> [] Session_Info {
    lobby_expire(lobby, now_ms);

    result: [..] Session_Info;
    result.allocator = temp;

    for < lobby.sessions {
        if map.count == 0 || it.map == map array_add(*result, it);
    }

    return result;
}

// Takes a seat: bumps the player count and returns the session to connect to. False when the id is unknown (or
// expired) or the session is full.
lobby_join :: (lobby: *Lobby, id: string, now_ms := -1) -> Session_Info, bool {
    lobby_expire(lobby, now_ms);
    info := lobby_find(lobby, id);
    if !info || info.players >= info.max_players return .{}, false;

    info.players += 1;

    return info.*, true;
}

// Gives a seat back.
lobby_leave :: (lobby: *Lobby, id: string) {
    info := lobby_find(lobby, id);
    if info && info.players > 0 info.players -= 1;
}

// A host's "still here": refreshes the expiry and reports the real player count (negative keeps the old one).
lobby_heartbeat :: (lobby: *Lobby, id: string, players: s32 = -1, now_ms := -1) -> bool {
    info := lobby_find(lobby, id);
    if !info return false;

    info.updated_ms = ifx now_ms < 0 then lobby_now_ms() else now_ms;
    if players >= 0 info.players = min(players, info.max_players);

    return true;
}

// Removes a session. False when the id is unknown.
lobby_remove :: (lobby: *Lobby, id: string) -> bool {
    lobby_prepare(lobby);
    push_allocator(lobby.allocator);

    for lobby.sessions if it.id == id {
        lobby_release(it);
        array_ordered_remove_by_index(*lobby.sessions, it_index);
        return true;
    }

    return false;
}

// Drops sessions older than `ttl_ms` since their last heartbeat; returns how many.
lobby_expire :: (lobby: *Lobby, now_ms := -1) -> s64 {
    lobby_prepare(lobby);
    push_allocator(lobby.allocator);
    now := ifx now_ms < 0 then lobby_now_ms() else now_ms;
    dropped: s64;

    index := 0;

    while index < lobby.sessions.count {
        if now - lobby.sessions[index].updated_ms > lobby.ttl_ms {
            lobby_release(lobby.sessions[index]);
            array_ordered_remove_by_index(*lobby.sessions, index);
            dropped += 1;
        } else {
            index += 1;
        }
    }

    return dropped;
}

// Releases the lobby and every session in it.
lobby_free :: (lobby: *Lobby) {
    lobby_prepare(lobby);
    push_allocator(lobby.allocator);
    for lobby.sessions lobby_release(it);
    array_free(lobby.sessions);
}

// Registers the session a hosting `Net` describes (its name, map and client limit) and returns the id.
// `host` is the address clients should join.
lobby_announce :: (lobby: *Lobby, net: *Net, host: string, now_ms := -1) -> string {
    return lobby_create(lobby, net.config.session_name, host, net.config.map, net.config.max_clients, now_ms);
}

#scope_file

Time :: #import "Extensions/Time";

lobby_prepare :: (lobby: *Lobby) {
    if !lobby.allocator.proc lobby.allocator = context.allocator;
}

lobby_release :: (info: Session_Info) {
    free(info.id.data);
    free(info.name.data);
    free(info.host.data);
    free(info.map.data);
    free(info.created.data);
}

lobby_time_text :: (now_ms: s64) -> string {
    instant, error := Time.timestamp_from_millis(now_ms);
    if error.kind != .NONE return copy_string("");

    builder: String_Builder;

    Time.format(*builder, instant);

    return builder_to_string(*builder);
}
