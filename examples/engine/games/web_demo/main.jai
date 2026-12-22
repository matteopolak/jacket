// A small game for the browser build, `jacket build --target web main.jai` from this folder. It uses what
// a web page gives a game: a texture and a sound fetched from `assets/`, the keyboard (Space plays the
// sound), the mouse and the frame clock. What happens is printed, one line each, so a page or a test
// can follow it.
#import "Basic";
#import,dir "../../modules/Engine";
#import,dir "../../modules/Engine_Math";

main :: () {
    if !run_game(.{ title = "Web demo", asset_root = "assets" }, (game: *Game) {
        spawn_camera(game, .{ 0, 2, 6 }, look_at = .{ 0, 0.5, 0 });
        spawn_sun(game);
        spawn_shape(game, .PLANE, color = .{ 0.35, 0.4, 0.35, 1 }, roughness = 0.9);
        box := spawn_shape(game, .BOX, .{ 0, 0.5, 0 }, color = .{ 0.85, 0.2, 0.2, 1 });

        add(*game.world, box, Spin.{ speed = 1 });

        texture := load_texture(*game.assets, "checker.png");
        ping := load_sound(*game.assets, "ping.wav");

        print("texture %\n", ifx is_valid(texture) then "loaded" else "missing");
        print("sound %\n", ifx is_valid(ping) then "loaded" else "missing");
        spawn_sprite(game, texture, .{ 1.6, 0.8, 0 }, .{ 1, 1 });
        spawn_text(game, "Space: ping. Esc: quit", .{ 16, 16, 0 });

        state := New(Demo_State);

        state.ping = ping;
        add_service(game, "web_demo", state, (g: *Game, data: *void) {
            free(data);
        });

        add_system(game, "demo", .UPDATE, (game: *Game) {
            input := *game.input;
            state := cast(*Demo_State) find_service(game, "web_demo");

            if key_pressed(input, .ESCAPE) || key_pressed(input, .PAD_BACK) game.quit = true;

            if key_pressed(input, .SPACE) {
                play_sound(game, state.ping);
                print("space\n");
            }

            // One line a second of game time shows the frame clock moves.
            seconds := cast(s64) game.time.real_time;

            if seconds != state.seconds {
                state.seconds = seconds;
                print("second % frame %\n", seconds, game.time.frame);
            }
        });
    }) exit(1);
}

// What the game keeps between frames.
Demo_State :: struct {
    ping: Audio_Handle;
    seconds: s64;
}
