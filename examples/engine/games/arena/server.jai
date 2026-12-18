// The dedicated arena server: a headless game that hosts a Net. Build with `jaic server.jai -exe arena-server`.
//
//   arena-server [--port N] [--ws] [--lobby URL [--public ADDRESS]] [--frames N]
//   arena-server --run-lobby PORT        runs only the lobby service
//
// --ws serves WebSocket (ws://host:PORT/net, what the browser build uses) instead of UDP. With --lobby the server
// registers with that lobby and sends a heartbeat every ten seconds; --public is the address it announces.
#import "Basic";
#import,dir "../../modules/Engine";
#import,dir "../../modules/Net";
#import,file "arena.jai";

Http :: #import "Extensions/Http";

server_lobby: string;
server_session: string;
server_since_beat: float;

server_setup :: (game: *Game, net: *Net) {
    arena_setup(game, net);
    add_system(game, "lobby heartbeat", .UPDATE, (game: *Game) {
        if server_session.count == 0 return;

        server_since_beat += game.time.dt;
        if server_since_beat < 10 return;

        server_since_beat = 0;
        arena_lobby_heartbeat(server_lobby, server_session, cast(s32) net_clients(arena_of(game).net).count);
    });
}

// The number after a flag; exits with an error when it is not a number.
number_argument :: (flag: string, value: string) -> int {
    number, ok := to_integer(value);
    if !ok {
        print("% needs a number, got '%'\n", flag, value);
        exit(2);
    }

    return number;
}

main :: () {
    args := get_command_line_arguments();
    config := arena_config(.{ name = "arena server", session_name = "Arena", map = "arena", max_clients = 8 });
    options := Game_Options.{ title = "arena-server", threads = 0 };
    public: string;
    lobby_port := 0;

    index := 1;

    while index < args.count {
        value := ifx index + 1 < args.count then args[index + 1] else "";

        if args[index] == "--port" {
            config.port = cast(u16) number_argument(args[index], value);
            index += 1;
        } else if args[index] == "--ws" config.kind = .WEBSOCKET;
        else if args[index] == "--lobby" {
            server_lobby = value;
            index += 1;
        } else if args[index] == "--public" {
            public = value;
            index += 1;
        } else if args[index] == "--frames" {
            options.frame_limit = number_argument(args[index], value);
            index += 1;
        } else if args[index] == "--run-lobby" {
            lobby_port = cast(s32) number_argument(args[index], value);
            index += 1;
        } else {
            print("unknown argument %\n", args[index]);
            exit(2);
        }

        index += 1;
    }

    if lobby_port {
        service: Lobby_Service;
        app: Http.App;

        lobby_routes(*app, *service);
        app.config.address = tprint(":%", lobby_port);
        error := Http.serve(*app);
        if error.kind != .NONE print("%\n", Http.error_text(error));

        return;
    }

    arena_register();

    if server_lobby.count {
        address := ifx public.count then public else tprint("127.0.0.1:%", config.port);
        server_session = arena_lobby_register(server_lobby, "Arena", address);
        print("lobby: % (session %)\n", ifx server_session.count then "registered" else "unreachable", server_session);
    }

    print("arena server listening on % port %\n", ifx config.kind == .WEBSOCKET then "WebSocket" else "UDP", config.port);
    run_dedicated_server(options, server_setup, config);
}
