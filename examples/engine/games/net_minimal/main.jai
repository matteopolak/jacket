// The smallest multiplayer game: every player is a box they move with WASD. Build with `jaic main.jai -exe net_minimal`.
//
//   net_minimal --server        headless server on UDP port 7777
//   net_minimal                 a window that joins 127.0.0.1:7777 (start a server first, or pass an address)
//   net_minimal HOST:PORT       a window that joins another machine
#import "Basic";
#import "Extensions/Linear";
#import,dir "../../modules/Engine_Math";
#import,dir "../../modules/Engine";
#import,dir "../../modules/Net";

address := "127.0.0.1:7777";

// Runs on the server and, as prediction, on the player's own client.
move :: (game: *Game, player: Entity, command: *Input_Command) {
    t := transform(game, player);
    t.position += Vec3.{ command.move.x, 0, -command.move.y } * 5 * game.time.fixed_dt;
}

// The server gives each joining client a box it owns.
spawn_player :: (net: *Net, client: u32) {
    spawn_with(*net.game.world, Transform.{ position = Vec3.{ cast(float) client, 0.5, 0 } }, Networked.{ owner = client });
}

// Both ends: movement rules, plus a box for every replicated entity that has none yet.
setup :: (game: *Game, net: *Net) {
    net_predict(net, move);
    add_system(game, "draw boxes", .UPDATE, (game: *Game) {
        missing: [..] Entity;
        missing.allocator = temp;
        for view: query(*game.world, .[Networked]) for entities(view) if !has(*game.world, it, Mesh_Renderer) array_add(*missing, it);
        for missing add(*game.world, it, Mesh_Renderer.{ mesh = shape_mesh(game, .BOX), material = plain_material(game, .{ 0.9, 0.4, 0.2, 1 }) });
    });
}

main :: () {
    args := get_command_line_arguments();
    config := Net_Config.{ on_client_connected = spawn_player };

    #if OS != .WASM {
        if args.count > 1 && args[1] == "--server" {
            run_dedicated_server(.{ threads = 0 }, setup, config);
            return;
        }
    }

    if args.count > 1 address = args[1];

    if !run_game(.{ title = "net_minimal" }, (game: *Game) {
        spawn_camera(game, .{ 0, 8, 6 }, look_at = .{ 0, 0, 0 });
        spawn_sun(game);
        spawn_shape(game, .PLANE, color = .{ 0.3, 0.35, 0.3, 1 });
        setup(game, net_join(game, address));
    }) exit(1);
}
