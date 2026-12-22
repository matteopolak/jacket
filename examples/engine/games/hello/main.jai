// The smallest game: a lit, spinning box on a floor, a camera you can move with WASD and the arrow
// keys, and a line of text. Build with `jaic main.jai -exe hello` from this folder.
#import "Basic";
#import,dir "../../modules/Engine";
#import,dir "../../modules/Engine_Math";
#import "Extensions/Linear";

main :: () {
    if !run_game(.{ title = "Hello, engine" }, (game: *Game) {
        spawn_camera(game, .{ 0, 2.5, 6 }, look_at = .{ 0, 0.5, 0 });
        spawn_sun(game);
        spawn_light(game, .{ 2, 1.5, 1 }, color = .{ 1, 0.5, 0.2, 1 });

        spawn_shape(game, .PLANE, color = .{ 0.35, 0.4, 0.35, 1 }, roughness = 0.9);
        box := spawn_shape(game, .BOX, .{ 0, 0.5, 0 }, color = .{ 0.85, 0.2, 0.2, 1 });

        add(*game.world, box, Spin.{ speed = 1 });
        spawn_shape(game, .SPHERE, .{ -1.6, 0.5, 0.5 }, metallic = 1, roughness = 0.2);

        spawn_text(game, "WASD/arrows or sticks to move, Esc or View to quit", .{ 16, 16, 0 });

        add_system(game, "fly", .UPDATE, (game: *Game) {
            input := *game.input;
            if key_pressed(input, .ESCAPE) || key_pressed(input, .PAD_BACK) game.quit = true;

            camera := transform(game, main_camera(game));
            move := wasd(input);
            turn := clamp(axis(input, .LEFT, .RIGHT) + input.pad.right_stick.x, -1, 1);

            camera.rotation = quat_axis_angle(.{ 0, 1, 0 }, -turn * game.time.dt) * camera.rotation;
            camera.position += camera.rotation * .{ move.x, 0, -move.y } * (4 * game.time.dt);
        });
    }) exit(1);
}
