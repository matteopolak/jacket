// The showcase as a game: every scene of the project, one key each (1 to 6). Build it with
// `jaic build.jai` and run it from this folder.
//
//   showcase                 plays the gallery
//   showcase --host          also hosts it on UDP port 7777 (open the network lab, key 6)
//   showcase --join HOST     joins a host: the replicated entities of the host's scene appear here
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import,dir "../../modules/Engine_Math";
#import,dir "../../modules/Engine";
#import,dir "../../modules/Net";

main :: () {
    if !run_game(.{ title = "Jacket showcase", asset_root = "assets" }, (game: *Game) {
        register_builtin_components();
        register_components(.[Networked]);

        enable_physics(game);
        enable_physics_2d(game);
        enable_navigation(game);
        enable_animation(game);
        register_scripts(game);

        args := get_command_line_arguments();

        if args.count > 2 && args[1] == "--join" {
            net_join(game, args[2]);
            return;
        }

        loaded := load_scene_file(game, "assets/main.scene.json");

        if !loaded.ok {
            print("cannot load the gallery: %\n", loaded.error);
            game.quit = true;
            return;
        }

        if args.count > 1 && args[1] == "--host" net_host(game);

        add_system(game, "quit", .UPDATE, (game: *Game) {
            if key_pressed(*game.input, .ESCAPE) || key_pressed(*game.input, .PAD_BACK) game.quit = true;
        });
    }) exit(1);
}
