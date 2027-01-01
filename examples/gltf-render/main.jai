// Renders a glTF model to a PNG without a graphics card. See README.md.

#import "Basic";
Args :: #import "Extensions/Args";
F :: #import "Extensions/File";
#import "Extensions/Image";

#import,dir "render";

Options :: struct {
    model: string; @Arg(positional)
    out := "render.png"; @Arg(short="o")
    width := 800; @Arg(range(1, 8192))
    height := 600; @Arg(range(1, 8192))
    angle := 30.0;
    threads := 4; @Arg(short="t", range(0, 64))
    save_model: string;
}

HELP :: Args.Help(Options).{
    about = "Renders a glTF model to a PNG.",
    model = "A .glb, or a .gltf with its data inside; a built-in scene when left out",
    out = "Where to write the picture",
    width = "Width of the picture in pixels",
    height = "Height of the picture in pixels",
    angle = "Degrees to turn around the model",
    threads = "Drawing threads; 0 draws on the main thread",
    save_model = "Write the built-in scene to this .glb and stop",
};

main :: () {
    options, _ := Args.parse(Options, HELP);

    if options.save_model {
        glb := demo_model();
        failure := F.write_text(options.save_model, glb);

        check(failure);

        return;
    }

    bytes: string;

    if options.model {
        read, failure := F.read_text(options.model);

        check(failure);
        bytes = read;
    } else {
        bytes = demo_model();
    }

    scene, problem := load_scene(bytes);

    if problem {
        log_error("Cannot load the model: %", problem);
        exit(1);
    }

    defer free_scene(*scene);

    camera := frame_camera(scene, options.angle * PI / 180);
    picture := render(scene, camera, cast(s32) options.width, cast(s32) options.height, options.threads);

    defer free(*picture);

    png, error := encode_image(picture, .PNG);

    if error.kind != .NONE {
        log_error("Cannot encode the picture: %", error_text(error));
        exit(1);
    }

    defer array_free(png);

    failure := F.write_text(options.out, cast(string) png);

    check(failure);
    print("% triangles, % x % written to %\n", scene.triangles.count, options.width, options.height, options.out);
}

#scope_file
#import "Math";

check :: (failure: F.Fs_Failure) {
    if F.failed(failure) {
        log_error("%", F.describe(failure));
        exit(1);
    }
}
