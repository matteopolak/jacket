// Draws the editor with a project open offscreen and writes a PNG of it. It needs a GPU adapter
// (Mesa's lavapipe will do) but no window.
//
//   jaic build_screenshot.jai - <project>          from this folder, then run .build/screenshot from the project folder
//
// The program opens the project's `assets/main.scene.json`, selects one entity, plays no frames
// (the scene shows as it is edited), and draws enough editor frames for the viewport's global
// illumination to settle.
// `screenshot [output]` writes to `output`, `screenshots/editor.png` by default.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import,dir "../../modules/Engine_Math";
#import,dir "../../modules/Engine";
// jailint: allow(unused_import) the plugins use it
UI :: #import "Extensions/UI";
Ed :: #import,dir "..";
Net :: #import,dir "../../modules/Net";
Files :: #import "Extensions/File";
Img :: #import "Extensions/Image";

WIDTH :: 1600;
HEIGHT :: 900;
FRAMES :: 48;
SELECTED :: "Gold 2"; // the entity whose cards the inspector shows // editor frames drawn before the picture, so global illumination settles

main :: () {
    args := get_command_line_arguments();
    output := ifx args.count > 1 then args[1] else "screenshots/editor.png";

    game := create_game(.{ title = "Jacket Editor", window = false, threads = 0 });

    defer destroy_game(game);

    register_builtin_components();
    register_components(.[Net.Networked]);
    register_scripts(game);

    gpu := UI.create_gpu();

    if !gpu {
        print("screenshot: no GPU adapter\n");
        exit(1);
    }

    defer UI.close(gpu);

    ui := UI.headless(.{ width = WIDTH, height = HEIGHT, system_fonts = true }); // the fonts a window would use

    defer UI.free(*ui);

    // The layout and preferences are the defaults: what the editor saves goes to a folder of its own.
    temp, failure := Files.make_temp_dir("jacket-screenshot-");

    if Files.failed(failure) {
        print("screenshot: no temporary folder\n");
        exit(1);
    }

    defer Files.remove_temp_dir(*temp);

    ed := Ed.create_editor(game, *ui, gpu, .{
        layout_path = Files.join(temp.path, "layout.json"),
        preferences_path = Files.join(temp.path, "preferences.json"),
        theme_dir = temp.path,
        demo_scene = false,
    });

    defer Ed.close_editor(ed);

    Ed.open_project(ed, ".");
    register_editor_plugins(ed);

    if !Ed.editor_open_scene(ed, "assets/main.scene.json") {
        print("screenshot: assets/main.scene.json did not open\n");
        exit(1);
    }

    // The hierarchy in front of the plugins' panes, and one entity selected so the inspector shows its cards.
    UI.dock_select(ed.dock, "hierarchy");

    selected := find_entity(*game.world, SELECTED);
    if selected != NO_ENTITY Ed.select_entities(ed, .[selected]);

    for 1..FRAMES {
        Ed.editor_frame(ed, 1.0 / 60);
        UI.frame_all(*ui);
    }

    renderer := UI.create_offscreen_renderer(WIDTH, HEIGHT, gpu = gpu);

    if !renderer {
        print("screenshot: no offscreen renderer\n");
        exit(1);
    }

    defer UI.close(renderer);

    image := UI.render_to_image(renderer, *ui, ui.theme_value.background);

    defer array_free(image.pixels);

    png, encoded := Img.encode_image(.{ width = cast(s32) image.width, height = cast(s32) image.height, format = .RGBA8, pixels = image.pixels }, .PNG);

    if encoded.kind != .NONE || !image.pixels.count {
        print("screenshot: the picture could not be drawn or encoded\n");
        exit(1);
    }

    Files.make_dir(Files.parent(output), parents = true);
    Files.write_all(output, png);
    print("%\n", output);
}
