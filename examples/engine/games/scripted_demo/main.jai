// A small game written as scripts: walk the player around (scripts/player.jai), collect the
// spinning pickups (scripts/pickup.jai) before health drains away (scripts/health.jai). The scene
// is assets/main.scene.json; everything that moves is a script component in it.
//
// Build from this folder with `jaic build.jai`, which adds the scripts and writes `scripted_demo`;
// run it from here too. To edit it, run the editor with `--project` set to this folder.
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import,dir "../../modules/Engine_Math";
#import,dir "../../modules/Engine";

SCENE :: "assets/main.scene.json";

main :: () {
    if !run_game(.{ title = "Scripted demo" }, (game: *Game) {
        register_scripts(game);

        loaded := load_scene_file(game, SCENE);
        if !loaded.ok {
            print("cannot load %: %\n", SCENE, loaded.error);
            game.quit = true;
            return;
        }

        add_system(game, "quit", .UPDATE, (game: *Game) {
            if key_pressed(*game.input, .ESCAPE) || key_pressed(*game.input, .PAD_BACK) game.quit = true;
        });
    }) exit(1);
}
