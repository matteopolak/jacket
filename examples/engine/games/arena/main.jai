// The arena client: a window with the arena and a connection to a server. Build with `jaic main.jai -exe arena`.
//
//   arena                      host a game here and play in it (others join your address)
//   arena --host [PORT]        the same, on PORT (default 7777)
//   arena --join ADDRESS       join a server: "host:port" (UDP) or "ws://host:port/net" (WebSocket)
//   arena --lobby URL          ask the lobby at URL for a game and join it
//
// Move with WASD, fire with space or the left mouse button, Esc quits. In the browser (`-os wasm`) the client joins
// ws://localhost:7777/net, the WebSocket address of `arena-server --ws`.
#import "Basic";
#import "String";
#import "Extensions/Linear";
#import,dir "../../modules/Engine_Math";
#import,dir "../../modules/Engine";
#import,dir "../../modules/Net";
#import,file "arena.jai";

client_address: string = "127.0.0.1:7777";
client_name: string = "player";

client_setup :: (game: *Game) {
    net := net_join(game, client_address, arena_config(.{ name = client_name }));
    arena_setup(game, net, visuals = true);
}

#if OS == .WASM {
    main :: () {
        arena_register();
        client_address = "ws://localhost:7777/net";
        if !run_game(.{ title = "Arena" }, client_setup) exit(1);
    }
} else {
    main :: () {
        args := get_command_line_arguments();
        host := args.count < 2;
        port: u16 = 7777;
        lobby: string;

        index := 1;

        while index < args.count {
            value := ifx index + 1 < args.count then args[index + 1] else "";

            if args[index] == "--host" {
                host = true;

                if value.count && value[0] != #char "-" {
                    port = cast(u16) to_integer(value);
                    index += 1;
                }
            } else if args[index] == "--join" {
                client_address = value;
                index += 1;
            } else if args[index] == "--lobby" {
                lobby = value;
                index += 1;
            } else if args[index] == "--name" {
                client_name = value;
                index += 1;
            } else {
                print("unknown argument %\n", args[index]);
                exit(2);
            }

            index += 1;
        }

        arena_register();

        if lobby.count {
            found := arena_lobby_find(lobby);
            if found.count == 0 {
                print("no game with a free seat at %\n", lobby);
                exit(1);
            }

            client_address = found;
            host = false;
        }

        if host {
            client_address = tprint("127.0.0.1:%", port);
            run_hosted(port);
        } else {
            if !run_game(.{ title = "Arena" }, client_setup) exit(1);
        }
    }

    // Hosting and playing at once: the server is a second, headless game in this process, listening on UDP like any
    // dedicated server, and the window joins it over 127.0.0.1. A system of the window's game ticks it every frame.
    Hosted :: struct {
        game: *Game;
        net: *Net;
    }

    hosted_port: u16;

    hosted_setup :: (game: *Game) {
        hosted := New(Hosted);
        hosted.game = create_game(.{ window = false, threads = 0 });
        hosted.net = net_host(hosted.game, arena_config(.{ port = hosted_port, max_clients = 8, name = "host", map = "arena" }));
        arena_setup(hosted.game, hosted.net);

        add_service(game, "hosted server", hosted, (game: *Game, data: *void) {
            hosted := cast(*Hosted) data;
            net_close(hosted.net);
            destroy_game(hosted.game);
            free(hosted);
        });

        add_system(game, "hosted server", .PRE_UPDATE, (game: *Game) {
            hosted := cast(*Hosted) find_service(game, "hosted server");
            tick(hosted.game, game.time.dt);
            active_profiler = *game.profiler; // the nested tick took it over
        }, -1000);

        client_setup(game);
    }

    run_hosted :: (port: u16) {
        hosted_port = port;
        if !run_game(.{ title = "Arena (hosting)" }, hosted_setup) exit(1);
    }
}
