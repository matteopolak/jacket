// The editor as a program: `run_editor` is all of `main`. `main.jai` runs it without scripts;
// `scripted_main.jai` runs it with a project's scripts compiled in (see `scripts.jai`).
//
// Arguments:
//   --project <folder>   the game's folder: `scripts/` and `assets/` (default: the showcase project)
//   --scene <file>       a scene to open (default: `<project>/assets/main.scene.json` when it exists)
//   --restore <file>     the state a script reload saved; the editor comes back as it was
//   --hot-reload         build the project's scripts and plugins as libraries and swap them in as they change, with
//                        no restart (for an editor built without the project's scripts; see hot.jai)
//   --blank              open the small procedural scene instead of the showcase project

// What the editor was started with.
Editor_Arguments :: struct {
    project: string;
    scene: string;
    restore: string;
    hot_reload: bool;
    blank: bool;
}

// Reads the editor's arguments; unknown ones are reported and skipped.
parse_editor_arguments :: (args: [] string) -> Editor_Arguments {
    result: Editor_Arguments;
    index := 1;

    while index < args.count {
        arg := args[index];
        value := ifx index + 1 < args.count then args[index + 1] else "";

        if arg == "--project" && value.count {
            result.project = value;
            index += 2;
            continue;
        }

        if arg == "--scene" && value.count {
            result.scene = value;
            index += 2;
            continue;
        }

        if arg == "--restore" && value.count {
            result.restore = value;
            index += 2;
            continue;
        }

        if arg == "--hot-reload" {
            result.hot_reload = true;
            index += 1;
            continue;
        }

        if arg == "--blank" {
            result.blank = true;
            index += 1;
            continue;
        }

        print("editor: unknown argument '%'\n", arg);
        index += 1;
    }

    return result;
}

// Runs the editor until its window closes. `register_scripts` and `register_plugins` are the generated
// procedures of a scripted build: the project's script components and its editor plugins (null without them). When a script build succeeds the window closes and the
// process becomes the new build, with the project and the state to restore.
run_editor :: (register_scripts: (game: *Game) = null, register_plugins: (ed: *Editor) = null) {
    restart := run_editor_session(register_scripts, register_plugins);
    if !restart.executable.count return;

    // Everything is closed; the new build takes over this process.
    if !Editor_System.replace_process(restart.executable, "--project", restart.project, "--restore", restart.state) {
        print("editor: cannot start the new build %\n", restart.executable);
    }
}

#scope_file

// The project the editor opens when it is started with no arguments.
SHOWCASE_PROJECT :: #run Editor_Fs.normalize(tprint("%/../games/showcase", #filepath));

Editor_System :: #import "Extensions/System";
Editor_Fs :: #import "Extensions/File";

// What to restart into after a script build, or nothing.
Editor_Restart :: struct {
    executable: string;
    project: string;
    state: string;
}

// The editor from start to close; returns what to restart into when a script build asked for it.
run_editor_session :: (register_scripts: (game: *Game), register_plugins: (ed: *Editor)) -> Editor_Restart {
    args := parse_editor_arguments(get_command_line_arguments());

    // With nothing asked for, the editor opens the showcase project. Its scripts are built in on the
    // first start: the editor builds them and restarts into the result.
    showcase := Editor_Fs.is_directory(SHOWCASE_PROJECT);
    default_project := showcase && !args.blank && !args.project.count && !args.scene.count && !args.restore.count;

    if default_project args.project = SHOWCASE_PROJECT;

    game := create_game(.{ title = "Jacket Editor", window = false, threads = 0 });

    defer destroy_game(game);

    // Script components are registered before any scene names them.
    register_builtin_components();
    register_components(.[Net_Mod.Networked]); // scenes may hold networked entities
    if register_scripts register_scripts(game);

    // One GPU for the UI and the viewport's renderer: the adapter is chosen without a surface, and
    // the window the UI opens presents through it.
    gpu := create_gpu();

    if !gpu {
        print("editor: no GPU adapter is available\n");
        return .{};
    }

    defer close(gpu);

    ui := headless(.{ width = 1600, height = 900 });

    defer free(*ui);

    scene := args.scene;
    if !scene.count && args.project.count {
        default := tprint("%/assets/main.scene.json", args.project);
        if Editor_Fs.is_file(default) scene = default;
    }

    config := Editor_Config.{ external_mount = true, drive_frames = true };
    config.demo_scene = !scene.count && !args.restore.count && !default_project;

    // The UI loop has no frame callback, so the editor's own timer calls `editor_frame`.
    ed := create_editor(game, *ui, gpu, config);

    if args.project.count open_project(ed, args.project);
    if register_plugins register_plugins(ed);
    if args.hot_reload enable_hot_reload(ed);

    // A program without the project's scripts cannot read a scene that uses them: it waits for the
    // build, and the program built with them opens the scene.
    waiting_for_scripts := ed.scripts.state == .OUT_OF_DATE;

    if args.restore.count {
        restored := load_reload_state(ed, args.restore);
        if (!restored || entity_count(*game.world) == 0) && scene.count editor_open_scene(ed, scene);
    } else if scene.count && !waiting_for_scripts {
        editor_open_scene(ed, scene);
    }

    ok := run_app(.{ title = "Jacket Editor", width = 1600, height = 900, gpu = gpu, title_bar = .INTEGRATED }, ed, editor_build, *ui);
    if ok editor_save_layout(ed);
    else print("editor: could not open the window\n");

    restart: Editor_Restart;

    if ed.scripts.restart {
        restart.executable = copy_string(scripts_output(ed));
        restart.project = copy_string(ed.scripts.project);
        restart.state = copy_string(reload_state_path(ed));
    }

    close_editor(ed);

    return restart;
}
