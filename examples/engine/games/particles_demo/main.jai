// Fire, smoke, sparks and a fountain, all procedural. Build with `jaic main.jai -exe particles_demo`
// from this folder.
#import "Basic";
#import "Extensions/Linear";
#import,dir "../../modules/Engine";
#import,dir "../../modules/Engine_Math";

#load "scene.jai";

demo: Demo;

main :: () {
    if !run_game(.{ title = "Particles" }, (game: *Game) {
        demo = build_particles_demo(game);

        add_system(game, "demo", .UPDATE, (game: *Game) {
            input := *game.input;
            if key_pressed(input, .ESCAPE) || key_pressed(input, .PAD_BACK) game.quit = true;

            drive_particles_demo(game, demo);

            camera := transform(game, main_camera(game));
            move := wasd(input);
            turn := clamp(axis(input, .LEFT, .RIGHT) + input.pad.right_stick.x, -1, 1);

            camera.rotation = quat_axis_angle(.{ 0, 1, 0 }, -turn * game.time.dt) * camera.rotation;
            camera.position += camera.rotation * .{ move.x, 0, -move.y } * (4 * game.time.dt);
        }, edit_mode = true);
    }) exit(1);
}
