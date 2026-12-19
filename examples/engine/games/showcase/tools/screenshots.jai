// Draws every scene of the showcase offscreen and writes a PNG of each to `screenshots/`. It
// needs a GPU adapter (Mesa's lavapipe will do) but no window.
//
//   jaic build_screenshots.jai          from this folder, then run .build/screenshots from the project folder
//
// The run plays each scene for a couple of seconds first, so physics has settled, the crowd has
// started walking and global illumination has had frames to converge.
#import "Basic";
#import "String";
#import "Extensions/Linear";
#import "Extensions/Color";
#import "Extensions/WebGPU";
#import "Extensions/Image";
#import,dir "../../../modules/Engine_Math";
#import,dir "../../../modules/Engine";
#import,dir "../../../modules/Net";

Files :: #import "Extensions/File";

SCENES :: string.["main", "terrain", "physics", "town", "platformer", "netlab", "type"];
WIDTH :: 960;
HEIGHT :: 540;
PLAY_FRAMES :: 180; // simulated without drawing
DRAW_FRAMES :: 24; // drawn, so global illumination settles

main :: () {
    gpu: Gpu_Device;

    if !create_device(*gpu) {
        print("screenshots: no GPU adapter\n");
        exit(1);
    }

    settings: Render_Settings;
    settings.gi_hysteresis = 0.7; // settle in a few frames
    settings.gi_probes_per_frame = 4096;

    target := create_texture(*gpu, WIDTH, HEIGHT, .RGBA8Unorm, .RenderAttachment | .CopySrc | .TextureBinding);

    // `screenshots [scene...]` draws only the scenes named; `--frames N` plays N frames first.
    args := get_command_line_arguments();
    wanted: [..] string;
    play_frames := PLAY_FRAMES;
    i := 1;

    while i < args.count {
        if args[i] == "--frames" && i + 1 < args.count {
            play_frames = cast(s64) string_to_int(args[i + 1]);
            i += 1;
        } else {
            array_add(*wanted, args[i]);
        }

        i += 1;
    }

    for SCENES {
        if wanted.count {
            listed := false;
            for name: wanted if name == it listed = true;
            if !listed continue;
        }

        // A renderer keeps what it uploaded by asset handle, and every game numbers its assets from
        // the start, so each scene gets its own.
        renderer := create_renderer(*gpu, .RGBA8Unorm, settings);
        game := create_game(.{ window = false, threads = 0, asset_root = "assets" });

        game.view_size = .{ WIDTH, HEIGHT };

        register_builtin_components();
        register_components(.[Networked]);
        enable_physics(game);
        enable_physics_2d(game);
        enable_navigation(game);
        enable_animation(game);
        register_scripts(game);

        loaded := load_scene_file(game, tprint("assets/%.scene.json", it));

        if !loaded.ok {
            print("screenshots: %: %\n", it, loaded.error);
            exit(1);
        }

        for 1..play_frames tick(game, 1.0 / 60);

        for 1..DRAW_FRAMES {
            tick(game, 1.0 / 60);
            render(renderer, game, target);
        }

        pixels := read_pixels(renderer, target);
        png, failure := encode_image(.{ width = WIDTH, height = HEIGHT, format = .RGBA8, pixels = pixels }, .PNG);

        Files.make_dir("screenshots", parents = true);

        if failure.kind != .NONE {
            print("screenshots: %: the picture could not be encoded\n", it);
            exit(1);
        }

        Files.write_all(tprint("screenshots/%.png", it), png);
        print("screenshots/%.png\n", it);

        array_free(pixels);
        wait_idle(*gpu);
        destroy_renderer(renderer);
        destroy_game(game);
    }

    release(*target);
    close(*gpu);
}
