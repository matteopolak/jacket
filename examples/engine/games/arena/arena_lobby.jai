// Finding games: a server registers with a lobby service (`arena-server --run-lobby PORT` is one) and a client asks it
// for a session to join. All calls are short HTTP requests; outside an `Io` fiber each one runs its own scheduler.

ArenaHttp :: #import "Extensions/Http";
ArenaIo :: #import "Extensions/Io";

Arena_Lobby_Job :: struct {
    mode: enum {
        REGISTER;
        HEARTBEAT;
        FIND;
    };
    url: string;
    name: string;
    address: string;
    players: s32;
    id: string; // REGISTER fills it, HEARTBEAT reads it
    found: string; // FIND fills it with the host to join
    ok: bool;
}

arena_lobby_job: Arena_Lobby_Job;

// Registers this server with the lobby at `url`; `address` is what clients should join. Returns the session id (owned
// by the caller), or "" when the lobby could not be reached.
arena_lobby_register :: (url: string, name: string, address: string) -> string {
    arena_lobby_job = .{ mode = .REGISTER, url = url, name = name, address = address };
    arena_lobby_run();
    return ifx arena_lobby_job.ok then arena_lobby_job.id else "";
}

// Tells the lobby the session is alive and how many players it has.
arena_lobby_heartbeat :: (url: string, id: string, players: s32) -> bool {
    arena_lobby_job = .{ mode = .HEARTBEAT, url = url, id = id, players = players };
    arena_lobby_run();
    return arena_lobby_job.ok;
}

// Asks the lobby for a game with a free seat and takes it. Returns the address to join (owned by the caller), or "".
arena_lobby_find :: (url: string) -> string {
    arena_lobby_job = .{ mode = .FIND, url = url };
    arena_lobby_run();
    return ifx arena_lobby_job.ok then arena_lobby_job.found else "";
}

#scope_file

arena_lobby_run :: () {
    if ArenaIo.in_scheduler() arena_lobby_body();
    else ArenaIo.io_run(arena_lobby_body);
}

arena_lobby_body :: () {
    job := *arena_lobby_job;
    client: ArenaHttp.Client;

    defer ArenaHttp.free(*client);

    if job.mode == {
        case .REGISTER;
            info, ok := lobby_client_register(*client, job.url, .{ name = job.name, host = job.address, map = "arena", max_players = 8 });

            job.ok = ok;

            if ok {
                job.id = copy_string(info.id);
                lobby_info_free(*info);
            }

        case .HEARTBEAT;
            job.ok = lobby_client_heartbeat(*client, job.url, job.id, job.players);

        case .FIND;
            list, ok := lobby_client_list(*client, job.url, "arena");
            if ok {
                for list if it.players < it.max_players {
                    joined, joined_ok := lobby_client_join(*client, job.url, it.id);
                    if joined_ok {
                        job.found = copy_string(joined.host);
                        job.ok = true;
                        lobby_info_free(*joined);
                        break;
                    }
                }

                lobby_list_free(*list);
            }
    }
}
