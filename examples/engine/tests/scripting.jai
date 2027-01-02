// Scripts: discovery, the runtime (start, update, play and edit mode), the New Script template,
// compile errors, reflection and scene files, and a reload into a rebuilt program that keeps the
// editor's state. The build tests run jaic on small projects written to a temporary folder and run
// the headless program it makes.

#import "Basic";
#import "String";
#import "Extensions/Testing";
#import "Extensions/UI";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

Scripting_Fs :: #import "Extensions/File";
Scripting_Sys :: #import "Extensions/System";
Scripting_Process :: #import "Process";

SCRIPTING_ENGINE_DIR :: #run Scripting_Fs.normalize(tprint("%/..", #filepath));

// --- Components of the runtime tests ---

Script_Counter :: struct @Script {
    starts: s32;
    updates: s32;
    last_dt: float;
}

Script_Ticker :: struct @Script @EditMode {
    updates: s32;
}

Script_Data :: struct @Script {
    hp: float = 100; @Range(0,500)
    label: string;
    target: Entity;
}

// What `register_scripts` would write for the structs above.
register_test_scripts :: (game: *Game) {
    add_script(game, Script_Counter, "scripts/counter.jai", 1,
        start = (data: *void, entity: Entity, game: *Game) {
            (cast(*Script_Counter) data).starts += 1;
        },
        update = (data: *void, entity: Entity, game: *Game, dt: float) {
            counter := cast(*Script_Counter) data;
            counter.updates += 1;
            counter.last_dt = dt;
        });

    add_script(game, Script_Ticker, "scripts/ticker.jai", 1,
        update = (data: *void, entity: Entity, game: *Game, dt: float) {
            (cast(*Script_Ticker) data).updates += 1;
        });

    add_script(game, Script_Data, "scripts/data.jai", 1);
}

scripting_headless :: () -> *Game {
    game := create_game(.{ window = false, threads = 0 });
    register_builtin_components();
    register_test_scripts(game);
    return game;
}

// A project folder with these script files (path, text pairs).
Script_Project :: struct {
    dir: Scripting_Fs.Temp_Dir;
}

make_script_project :: (files: ..string) -> Script_Project {
    project: Script_Project;
    dir, failure := Scripting_Fs.make_temp_dir("jacket-scripts-");

    assert(!Scripting_Fs.failed(failure));
    project.dir = dir;

    for 0..files.count / 2 - 1 write_script_file(*project, files[it * 2], files[it * 2 + 1]);

    return project;
}

write_script_file :: (project: *Script_Project, path: string, text: string) {
    full := Scripting_Fs.join(project.dir.path, path);
    Scripting_Fs.make_dir(Scripting_Fs.parent(full), parents = true);
    assert(!Scripting_Fs.failed(Scripting_Fs.write_text(full, text)));
}

// --- Discovery ---

scripting_finds_scripts_in_the_project :: (t: *Test) {
    project := make_script_project(
        "scripts/zeta.jai", "Zeta :: struct @Script {}",
        "scripts/enemies/alpha.jai", "Alpha :: struct @Script {}",
        "scripts/.hidden.jai", "",
        "scripts/notes.txt", "not a script",
        "assets/thing.jai", "not in scripts");

    defer Scripting_Fs.remove_temp_dir(*project.dir);

    scripts := find_scripts(project.dir.path);

    defer free_scripts(*scripts);
    expect_equal(scripts.count, 2);
    expect_equal(scripts[0], "scripts/enemies/alpha.jai");
    expect_equal(scripts[1], "scripts/zeta.jai");

    // The stamp follows content, not the files' times.
    stamp := scripts_stamp(project.dir.path);

    expect(stamp != 0);
    write_script_file(*project, "scripts/zeta.jai", "Zeta :: struct @Script {}");
    expect_equal(scripts_stamp(project.dir.path), stamp);
    write_script_file(*project, "scripts/zeta.jai", "Zeta :: struct @Script { x: int; }");
    expect(scripts_stamp(project.dir.path) != stamp);

    empty := make_script_project();

    defer Scripting_Fs.remove_temp_dir(*empty.dir);
    expect_equal(scripts_stamp(empty.dir.path), 0);
    none := find_scripts(empty.dir.path);

    expect_equal(none.count, 0);
} @Test

// --- The runtime ---

scripting_runs_start_and_update_while_playing :: (t: *Test) {
    game := scripting_headless();

    defer destroy_game(game);
    world := *game.world;

    a := spawn_with(world, Script_Counter.{}, Script_Ticker.{});
    b := spawn_with(world, Script_Counter.{});

    // A game plays from the start: `start` once per entity, then `update` every frame.
    for 1..3 tick(game, 1.0 / 60);

    expect_equal(get(world, a, Script_Counter).starts, 1);
    expect_equal(get(world, a, Script_Counter).updates, 3);
    expect_equal(get(world, b, Script_Counter).updates, 3);
    expect_equal(get(world, a, Script_Ticker).updates, 3);
    expect_equal(get(world, a, Script_Counter).last_dt, 1.0 / 60);

    // A component added later starts before its first update.
    c := spawn_with(world, Script_Counter.{});

    tick(game, 1.0 / 60);
    expect_equal(get(world, c, Script_Counter).starts, 1);
    expect_equal(get(world, c, Script_Counter).updates, 1);

    // Paused: nothing runs. A step runs one update with the fixed step.
    game.state = .PAUSED;
    tick(game, 1.0 / 60);
    expect_equal(get(world, a, Script_Counter).updates, 4);
    step_once(game);
    tick(game, 1.0 / 60);
    expect_equal(get(world, a, Script_Counter).updates, 5);
    expect_equal(get(world, a, Script_Counter).last_dt, game.time.fixed_dt);

    // The edit view runs only scripts noted @EditMode.
    game.state = .EDITING;
    for 1..2 tick(game, 1.0 / 60);

    expect_equal(get(world, a, Script_Counter).updates, 5);
    expect_equal(get(world, a, Script_Ticker).updates, 7);

    // Playing again is a new session: every component starts again.
    game.state = .PLAYING;
    tick(game, 1.0 / 60);
    expect_equal(get(world, a, Script_Counter).starts, 2);
    expect_equal(get(world, b, Script_Counter).starts, 2);
} @Test

scripting_update_may_change_the_world :: (t: *Test) {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    world := *game.world;

    // Each update adds a component to its entity right away, moving it to another table; the loop
    // goes on with the next entity.
    add_script(game, Script_Counter, update = (data: *void, entity: Entity, game: *Game, dt: float) {
        (cast(*Script_Counter) data).updates += 1;
        add(*game.world, entity, Script_Data.{ hp = 1 });
        spawn_with(*game.world, Name.{ intern("spawned") });
    });

    entities: [4] Entity;
    for *entities it.* = spawn_with(world, Script_Counter.{});

    tick(game, 1.0 / 60);

    for entities {
        expect_equal(get(world, it, Script_Counter).updates, 1);
        expect(has(world, it, Script_Data));
    }

    expect_equal(entity_count(world), 8);
} @Test

scripting_runs_after_more_components_are_registered :: (t: *Test) {
    // The script is registered first; loading a scene registers the rest, growing the registry.
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    register_test_scripts(game);
    register_builtin_components();

    e := spawn_with(*game.world, Script_Counter.{});

    tick(game, 1.0 / 60);
    expect_equal(get(*game.world, e, Script_Counter).updates, 1);
} @Test

scripting_components_are_plain_components :: (t: *Test) {
    game := scripting_headless();

    defer destroy_game(game);

    // In the registry like any component, so the inspector and the Component menu list them.
    info := find_component("Script_Data");

    assert(info != null);
    expect(is_script(game, info));
    expect(!is_script(game, find_component("Transform")));
    expect(addable_component(info));

    fields := struct_fields(info.info,, temp);
    hp := find_field(fields, "hp");

    assert(hp != null);
    expect(hp.kind == .FLOAT && hp.has_range && hp.high == 500);
    expect(find_field(fields, "target") != null);

    script := find_script(game, "Script_Counter");

    expect(script != null && script.start != null && script.update != null && !script.edit_mode);
    expect(find_script(game, "Script_Ticker").edit_mode);
    expect(find_script(game, "Script_Data").update == null);

    // The Component menu offers them, like any other component.
    ed := create_editor(game, null, null, .{ demo_scene = false });

    defer close_editor(ed);
    select_only(ed, spawn_with(*game.world, Name.{ intern("holder") }));
    items: [..] Menu_Entry;
    items.allocator = temp;
    fill_component_menu(ed, *items);
    found := false;
    for category: items for category.submenu if it.label == pretty_name("Script_Data") found = it.enabled;

    expect(found);
} @Test

scripting_components_round_trip_through_scene_files :: (t: *Test) {
    game := scripting_headless();

    defer destroy_game(game);
    world := *game.world;

    target := spawn_with(world, Name.{ intern("target") }, Transform.{});

    spawn_with(world, Name.{ intern("hero") }, Script_Data.{ hp = 42, label = intern("brave"), target = target }, Script_Counter.{ updates = 9 });

    text := scene_to_string(world, *game.assets);

    defer free(text);
    expect(contains(text, "\"Script_Data\""));

    other := scripting_headless();

    defer destroy_game(other);
    result := load_scene(other, text);

    expect(result.ok && result.warnings == 0);

    hero := find_entity(*other.world, "hero");
    data := get(*other.world, hero, Script_Data);

    assert(data != null);
    expect_equal(data.hp, 42.0);
    expect_equal(data.label, "brave");
    expect(data.target == find_entity(*other.world, "target"));
    expect_equal(get(*other.world, hero, Script_Counter).updates, 9);

    again := scene_to_string(*other.world, *other.assets);

    defer free(again);
    expect_equal(again, text);
} @Test

// --- New Script ---

scripting_new_script_names_and_template :: (t: *Test) {
    expect_equal(script_file_for("Health"), "scripts/health.jai");
    expect_equal(script_file_for("HealthBar"), "scripts/health_bar.jai");
    expect_equal(script_file_for("Door_Opener"), "scripts/door_opener.jai");
    expect_equal(script_file_for("health"), "");
    expect_equal(script_file_for("Has Space"), "");
    expect_equal(script_file_for(""), "");

    text := script_source("Spinner");

    defer free(text);
    expect(contains(text, "Spinner :: struct @Script {"));
    expect(contains(text, "start :: (self: *Spinner, entity: Entity, game: *Game) {"));
    expect(contains(text, "update :: (self: *Spinner, entity: Entity, game: *Game, dt: float) {"));
    expect(!contains(text, "NAME"));

    // Writing it: the file appears and the name waits to be offered; a second one is refused.
    project := make_script_project();

    defer Scripting_Fs.remove_temp_dir(*project.dir);
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := create_editor(game, null, null, .{ demo_scene = false });

    defer close_editor(ed);

    open_project(ed, project.dir.path);
    expect(ed.scripts.state == .NO_SCRIPTS);

    ed.scripts.auto_build = false;
    ed.scripts.build_file = "/jacket-no-such-build.jai"; // the build itself is tested below
    path := create_script(ed, "Spinner");

    expect(Scripting_Fs.is_file(path));
    expect_equal(ed.scripts.pending, "Spinner");
    expect(pending_script(ed) == null); // not in this program until a build brings it
    poll_script_build(ed, wait = true);
    expect(ed.scripts.state == .FAILED);

    expect_equal(create_script(ed, "Spinner"), "");
    expect_equal(create_script(ed, "bad name"), "");
    expect_equal(create_script(ed, "Transform"), ""); // a component of that name exists
} @Test

// --- Errors ---

scripting_parses_compile_errors :: (t: *Test) {
    output := #string END
/p/scripts/health.jai:12:9: error[type-mismatch]: type mismatch: expected `float`, found `string`
        hp = "full";
        ^^^^
/p/scripts/health.jai:3:1: note: declared here
/other/place.jai:1:2: error: unknown identifier `x`
a line that is no error
END

    errors := parse_script_errors(output, "/p");

    defer {
        for *errors free_script_error(it);
        array_free(errors);
    }

    expect_equal(errors.count, 2);
    expect_equal(errors[0].file, "scripts/health.jai");
    expect_equal(errors[0].line, 12);
    expect_equal(errors[0].column, 9);
    expect_equal(errors[0].message, "type mismatch: expected `float`, found `string`");
    expect_equal(errors[1].file, "/other/place.jai");
    expect_equal(script_error_text(errors[0]), "scripts/health.jai:12:9: type mismatch: expected `float`, found `string`");
} @Test

// --- Building and reloading ---

// A headless program built like the editor (`editor/build.jai`), whose `main` loads a reload state
// and prints what came back.
HOST_BUILD :: #string END
#import "Basic";
#import "Compiler";
#import,dir "ENGINE/modules/Script_Build";

#run {
    set_build_options_dc(.{ do_output = false });
    args := get_build_options().compile_time_command_line;
    if !build_with_scripts(.{ root = tprint("%/host.jai", #filepath), project = args[0], output = args[1] }) exit(1);
}
END

HOST_MAIN :: #string END
#import "Basic";
#import "String";
#import,dir "ENGINE/modules/Engine_Math";
#import,dir "ENGINE/modules/Engine";
Editor_Program :: #import,dir "ENGINE/editor";

main :: () {
    args := get_command_line_arguments();
    game := create_game(.{ window = false, threads = 0 });
    register_builtin_components();
    register_scripts(game);

    ed := Editor_Program.create_editor(game, null, null, .{ demo_scene = false });
    if !Editor_Program.load_reload_state(ed, args[1]) exit(2);

HEALTH_QUERY

    print("selected %\n", Editor_Program.display_name(*game.world, ed.primary));
    print("camera yaw %\n", ed.camera.yaw);
    print("undo %\n", ed.undo.done.count);
    print("scene %\n", ed.scene_path);
}
END

// What the reload test's program was before: `armor` goes away, `max_hp` is new.
Reload_Health :: struct @Script {
    hp: float = 100;
    armor: s32 = 3;
}

RELOADED_HEALTH :: #string END
// The new version of the component: `hp` stays, `armor` moved, `max_hp` is new.
Reload_Health :: struct @Script {
    max_hp: float = 150;
    armor: s32 = 3;
    hp: float = 100;
}

update :: (health: *Reload_Health, entity: Entity, game: *Game, dt: float) {
    health.hp = min(health.hp + dt, health.max_hp);
}
END

HEALTH_QUERY :: #string END
    for view: query(*game.world, .[Reload_Health]) {
        for column(view, Reload_Health) print("hp % max_hp % armor %\n", it.hp, it.max_hp, it.armor);
    }
END

// A script with a string, whose default the component holds as a pointer into the program that made it.
Reload_Title :: struct @Script {
    title: string = "squire";
}

Reload_Follow :: struct @Script {
    target: Entity;
}

RELOADED_FOLLOW :: #string END
Reload_Follow :: struct @Script {
    target: Entity;
}
END

// Undoes the delete and the edit before it, then says what the reference names.
FOLLOW_QUERY :: #string END
    Editor_Program.undo(ed);
    Editor_Program.undo(ed);

    target := get(*ed.game.world, ed.primary, Reload_Follow).target;
    print("follows %\n", ifx alive(*ed.game.world, target) then get(*ed.game.world, target, Name).text else "nothing");
END

RELOADED_TITLE :: #string END
Reload_Title :: struct @Script {
    title: string = "squire";
}
END

// Prints the selected entity as a scene writes it, then after each undo, then after redoing everything.
HISTORY_QUERY :: #string END
    show :: (ed: *Editor_Program.Editor, step: string) {
        text := serialize_entity(*ed.game.world, *ed.game.assets, ed.primary);
        print("% %\n", step, replace(replace(text, "\n", "",, temp), " ", "",, temp));
    }

    show(ed, "loaded");

    step := 0;
    while Editor_Program.undo(ed) {
        step += 1;
        show(ed, tprint("undo%", step));
    }

    while Editor_Program.redo(ed) {}
    show(ed, "redone");
END

// Prints, for each drawn entity, whether what it is drawn with is there: as loaded, then after undoing the delete.
ASSETS_QUERY :: #string END
    show :: (ed: *Editor_Program.Editor, step: string) {
        assets := *ed.game.assets;

        for Editor_Program.scene_entities(*ed.game.world) {
            renderer := get(*ed.game.world, it, Mesh_Renderer);
            if !renderer continue;

            material := get(*assets.materials, renderer.material);
            textured := material != null && get(*assets.textures, material.base_color_texture);
            print("% % mesh % material % texture %\n", step, get(*ed.game.world, it, Name).text, get(*assets.meshes, renderer.mesh) != null, material != null, textured);
        }
    }

    show(ed, "loaded");
    Editor_Program.undo(ed);
    show(ed, "undone");
END

// Writes the host's files into the project and points the editor's builds at them.
// `query` is what the host prints after loading. The default names `Reload_Health`, so a project without that script
// passes another: the host then has no errors of its own.
use_script_host :: (ed: *Editor, project: *Script_Project, query := HEALTH_QUERY) {
    main_text := replace(HOST_MAIN, "HEALTH_QUERY", query,, temp);

    write_script_file(project, "host_build.jai", replace(HOST_BUILD, "ENGINE", SCRIPTING_ENGINE_DIR,, temp));
    write_script_file(project, "host.jai", replace(main_text, "ENGINE", SCRIPTING_ENGINE_DIR,, temp));
    ed.scripts.build_file = copy_string(Scripting_Fs.join(project.dir.path, "host_build.jai"));
    ed.scripts.auto_build = false;
}

scripting_reload_keeps_the_scene_selection_camera_and_history :: (t: *Test) {
    project := make_script_project("scripts/health.jai", RELOADED_HEALTH);

    defer Scripting_Fs.remove_temp_dir(*project.dir);

    // This program has the old Reload_Health.
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    add_script(game, Reload_Health);
    ed := create_editor(game, null, null, .{ demo_scene = false });

    defer {
        Basic.free(ed.scripts.build_file.data);
        close_editor(ed);
    }

    world := *game.world;

    spawn_with(world, Name.{ intern("filler") });
    knight := spawn_with(world, Name.{ intern("knight") }, Transform.{}, Reload_Health.{ hp = 42, armor = 7 });

    spawn_with(world, Name.{ intern("ogre") }, Transform.{}, Reload_Health.{ hp = 300 });
    despawn(world, find_entity(world, "filler")); // a hole in the handles

    select_only(ed, knight);
    ed.camera.yaw = 1.25;
    set_scene_path(ed, "assets/main.scene.json");

    // Two edits: one on Transform (kept: its layout is the same), then one on Reload_Health,
    // whose layout changes, so it and everything before it go.
    position := find_field(struct_fields(type_info(Transform),, temp), "position");

    set_field_vector(ed, component_target(knight, component_id(Transform)), position.*, .{ 2, 0, 0, 0 });
    hp := find_field(struct_fields(type_info(Reload_Health),, temp), "hp");

    set_field_number(ed, component_target(knight, component_id(Reload_Health)), hp.*, 50);
    position_y := find_field(struct_fields(type_info(Transform),, temp), "position");

    set_field_vector(ed, component_target(knight, component_id(Transform)), position_y.*, .{ 3, 0, 0, 0 });
    expect_equal(ed.undo.done.count, 3);

    // Build with the new script: the editor's own path, then the program it made.
    open_project(ed, project.dir.path);
    expect(ed.scripts.state == .OUT_OF_DATE);
    use_script_host(ed, *project);
    expect(start_script_build(ed));
    expect(ed.scripts.state == .BUILDING);
    poll_script_build(ed, wait = true);

    for ed.scripts.errors print("%\n", script_error_text(it));

    expect(ed.scripts.state != .FAILED);
    expect(ed.scripts.restart);
    expect(Scripting_Fs.is_file(scripts_output(ed)));
    expect(Scripting_Fs.is_file(reload_state_path(ed)));

    result := Scripting_Sys.run(scripts_output(ed), reload_state_path(ed));

    defer Scripting_Sys.free_run(*result);
    expect(Scripting_Sys.succeeded(result));

    // Field values come back by name; the new field takes its default.
    expect(contains(result.out, "hp 50 max_hp 150 armor 7\n"));
    expect(contains(result.out, "hp 300 max_hp 150 armor 3\n"));
    expect(contains(result.out, "selected knight\n"));
    expect(contains(result.out, "camera yaw 1.25\n"));
    expect(contains(result.out, "undo 1\n"));
    expect(contains(result.out, "scene assets/main.scene.json\n"));
} @Test

// The history is run by another process: what its steps hold of text and assets has to come by value.
scripting_reload_keeps_the_history_of_text_and_assets :: (t: *Test) {
    project := make_script_project("scripts/title.jai", RELOADED_TITLE);

    defer Scripting_Fs.remove_temp_dir(*project.dir);

    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    add_script(game, Reload_Title);
    ed := create_editor(game, null, null, .{ demo_scene = false });

    defer {
        Basic.free(ed.scripts.build_file.data);
        close_editor(ed);
    }

    world := *game.world;
    steel := add_material(*game.assets, .{}, "Steel");
    wood := add_material(*game.assets, .{}, "Wood");
    knight := spawn_with(world, Name.{ intern("knight") }, Transform.{}, Mesh_Renderer.{ material = steel });

    select_only(ed, knight);

    rename_entity(ed, knight, "sir");

    material := find_field(struct_fields(type_info(Mesh_Renderer),, temp), "material");

    set_field_bytes(ed, component_target(knight, component_id(Mesh_Renderer)), material.*, .{ size_of(type_of(wood)), cast(*u8) *wood });
    add_component_cmd(ed, knight, component_info(Reload_Title));

    title := find_field(struct_fields(type_info(Reload_Title),, temp), "title");

    set_field_string(ed, component_target(knight, component_id(Reload_Title)), title.*, "lord");
    remove_component_cmd(ed, knight, component_info(Reload_Title));
    expect_equal(ed.undo.done.count, 5);

    open_project(ed, project.dir.path);
    use_script_host(ed, *project, HISTORY_QUERY);
    expect(start_script_build(ed));
    poll_script_build(ed, wait = true);

    for ed.scripts.errors print("%\n", script_error_text(it));

    expect(ed.scripts.restart);

    result := Scripting_Sys.run(scripts_output(ed), reload_state_path(ed));

    defer Scripting_Sys.free_run(*result);
    expect(Scripting_Sys.succeeded(result), tprint("% %\n%\n%", result.status, result.code, result.out, result.err));

    line :: (out: string, step: string) -> string {
        for split(out, "\n",, temp) if begins_with(it, tprint("% ", step)) return it;
        return "";
    }

    // The step, then the name, the material and the title ("" for no component).
    expect_state :: (out: string, step: string, name: string, material: string, title: string) {
        state := line(out, step);

        expect(contains(state, tprint("\"text\":\"%\"", name)), state);
        expect(contains(state, tprint("\"material\":\"%\"", material)), state);

        if title.count expect(contains(state, tprint("\"title\":\"%\"", title)), state);
        else expect(!contains(state, "Reload_Title"), state);
    }

    expect_state(result.out, "loaded", "sir", "Wood", "");
    expect_state(result.out, "undo1", "sir", "Wood", "lord");
    expect_state(result.out, "undo2", "sir", "Wood", "squire");
    expect_state(result.out, "undo3", "sir", "Wood", "");
    expect_state(result.out, "undo4", "sir", "Steel", "");
    expect_state(result.out, "undo5", "knight", "Steel", "");
    expect_state(result.out, "redone", "sir", "Wood", "");
} @Test

// Meshes, materials and textures made by code live only in the process that made them; the scene and the history
// name them, so the process a script build restarts into has to be given them.
scripting_reload_keeps_the_assets_made_by_code :: (t: *Test) {
    project := make_script_project("scripts/title.jai", RELOADED_TITLE);

    defer Scripting_Fs.remove_temp_dir(*project.dir);

    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := create_editor(game, null, null, .{ demo_scene = false });

    defer {
        Basic.free(ed.scripts.build_file.data);
        close_editor(ed);
    }

    world := *game.world;

    // A shape of the engine, a primitive of the editor and a textured material of the game's own, on an entity that
    // only the history still holds.
    set_name(game, spawn_shape(game, .TORUS, color = .{ 0.9, 0.2, 0.1, 1 }), "ring");
    create_entity(ed, .SPHERE);

    white: Texture;
    white.width = 1;
    white.height = 1;
    array_resize(*white.pixels, 4);

    skin := add_material(*game.assets, .{ base_color_texture = add_texture(*game.assets, white, "white") }, "skin");
    gone := spawn_with(world, Name.{ intern("gone") }, Transform.{}, Mesh_Renderer.{ mesh = add_mesh(*game.assets, make_box(), "crate"), material = skin });

    delete_entity(ed, gone);

    open_project(ed, project.dir.path);
    use_script_host(ed, *project, ASSETS_QUERY);
    expect(start_script_build(ed));
    poll_script_build(ed, wait = true);

    for ed.scripts.errors print("%\n", script_error_text(it));

    expect(ed.scripts.restart);

    result := Scripting_Sys.run(scripts_output(ed), reload_state_path(ed));

    defer Scripting_Sys.free_run(*result);
    expect(Scripting_Sys.succeeded(result), tprint("% %\n%\n%", result.status, result.code, result.out, result.err));

    for string.["loaded ring mesh true material true", "loaded Sphere mesh true material true", "undone gone mesh true material true texture true"] {
        expect(contains(result.out, it), result.out);
    }
} @Test

// A reference in the history's bytes names its entity by handle, also one that only comes back with an undo in the
// process a script build restarted into.
scripting_reload_keeps_references_to_deleted_entities :: (t: *Test) {
    project := make_script_project("scripts/title.jai", RELOADED_TITLE);

    defer Scripting_Fs.remove_temp_dir(*project.dir);

    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    add_script(game, Reload_Follow);
    ed := create_editor(game, null, null, .{ demo_scene = false });

    defer {
        Basic.free(ed.scripts.build_file.data);
        close_editor(ed);
    }

    world := *game.world;
    prey := spawn_with(world, Name.{ intern("prey") }, Transform.{});
    hound := spawn_with(world, Name.{ intern("hound") }, Transform.{}, Reload_Follow.{ target = prey });
    none: Entity;
    field := find_field(struct_fields(type_info(Reload_Follow),, temp), "target");

    select_only(ed, hound);
    set_field_bytes(ed, component_target(hound, component_id(Reload_Follow)), field.*, .{ size_of(Entity), cast(*u8) *none });
    delete_entity(ed, prey);

    open_project(ed, project.dir.path);
    write_script_file(*project, "scripts/follow.jai", RELOADED_FOLLOW);
    use_script_host(ed, *project, FOLLOW_QUERY);
    expect(start_script_build(ed));
    poll_script_build(ed, wait = true);

    for ed.scripts.errors print("%\n", script_error_text(it));

    expect(ed.scripts.restart);

    result := Scripting_Sys.run(scripts_output(ed), reload_state_path(ed));

    defer Scripting_Sys.free_run(*result);
    expect(Scripting_Sys.succeeded(result), tprint("% %\n%\n%", result.status, result.code, result.out, result.err));
    expect(contains(result.out, "follows prey\n"), result.out);
} @Test

// An editor started by hand has neither `JAIC` nor `JAIC_STDLIB`: the script build runs the compiler that built the editor,
// with the standard library that compiler used, given to it alone.
scripting_build_needs_no_compiler_environment :: (t: *Test) {
    project := make_script_project("scripts/health.jai", RELOADED_HEALTH);

    defer Scripting_Fs.remove_temp_dir(*project.dir);

    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    add_script(game, Reload_Health);
    ed := create_editor(game, null, null, .{ demo_scene = false });

    defer {
        Basic.free(ed.scripts.build_file.data);
        close_editor(ed);
    }

    ed.scripts.ignore_compiler_variables = true;

    compiler, environment, problem := script_compiler(true);

    expect_equal(problem, "");
    expect(Scripting_Fs.is_file(compiler));
    assert(environment.count == 1);
    expect(begins_with(environment[0], "JAIC_STDLIB="));

    before := Basic.copy_string(Scripting_Sys.environment_variable("JAIC_STDLIB"));

    defer Basic.free(before);

    open_project(ed, project.dir.path);
    use_script_host(ed, *project);
    expect(start_script_build(ed));
    poll_script_build(ed, wait = true);

    for ed.scripts.errors print("%\n", script_error_text(it));

    expect(ed.scripts.state != .FAILED);
    expect(ed.scripts.restart);
    expect(Scripting_Fs.is_file(scripts_output(ed)));

    // The variable went to the compiler only.
    expect_equal(Scripting_Sys.environment_variable("JAIC_STDLIB"), before);
} @Test

scripting_reports_compile_errors_with_file_and_line :: (t: *Test) {
    project := make_script_project("scripts/broken.jai", #string END
Broken :: struct @Script { hp: float; }

start :: (broken: *Broken, entity: Entity, game: *Game) {
    broken.hp = "full";
}
END);

    defer Scripting_Fs.remove_temp_dir(*project.dir);

    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := create_editor(game, null, null, .{ demo_scene = false });

    defer {
        Basic.free(ed.scripts.build_file.data);
        close_editor(ed);
    }

    open_project(ed, project.dir.path);
    use_script_host(ed, *project, query = "");
    expect(start_script_build(ed));
    poll_script_build(ed, wait = true);

    expect(ed.scripts.state == .FAILED);
    expect(!ed.scripts.restart);
    assert(ed.scripts.errors.count >= 1);
    error := ed.scripts.errors[0];

    expect_equal(error.file, "scripts/broken.jai");
    expect_equal(error.line, 4);
    expect(contains(error.message, "mismatch"));

    // The console has it too, by file and line.
    found := false;
    for log_entries if it.level == .ERROR && begins_with(it.text, "scripts/broken.jai:4:") found = true;

    expect(found);

    // A `start` or `update` of the wrong shape is reported at its own line.
    write_script_file(*project, "scripts/broken.jai", #string END
Broken :: struct @Script { hp: float; }

update :: (broken: *Broken, dt: float) {
}
END);
    expect(start_script_build(ed));
    poll_script_build(ed, wait = true);

    expect(ed.scripts.state == .FAILED);
    assert(ed.scripts.errors.count >= 1);
    expect_equal(ed.scripts.errors[0].file, "scripts/broken.jai");
    expect_equal(ed.scripts.errors[0].line, 3);
    expect(contains(ed.scripts.errors[0].message, "update for script Broken must be (self: *Broken, entity: Entity, game: *Game, dt: float)"));
} @Test

// --- The scripted demo ---

DEMO_BUILD :: #string END
#import "Basic";
#import "Compiler";
#import,dir "ENGINE/modules/Script_Build";

#run {
    set_build_options_dc(.{ do_output = false });
    args := get_build_options().compile_time_command_line;
    if !build_with_scripts(.{ root = tprint("%/demo_host.jai", #filepath), project = "ENGINE/games/scripted_demo", output = args[0] }) exit(1);
}
END

// Plays games/scripted_demo without a window: holds D for a second, walking the player into the
// first pickup.
DEMO_HOST :: #string END
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import,dir "ENGINE/modules/Engine_Math";
#import,dir "ENGINE/modules/Engine";

main :: () {
    game := create_game(.{ window = false, threads = 0 });
    register_scripts(game);
    if !load_scene_file(game, "ENGINE/games/scripted_demo/assets/main.scene.json").ok exit(2);

    key_event(*game.input, .D, true);
    for 1..60 tick(game, 1.0 / 60);

    for view: query(*game.world, .[Player, Health, Transform]) {
        for column(view, Player) print("score %\n", it.score);
        for column(view, Health) print("hurt %\n", it.hp < it.max_hp);
        for column(view, Transform) print("walked %\n", it.position.x > 2);
    }

    print("shapes %\n", count_with(game, Mesh_Renderer));
    pickup := find_named(game, "Pickup");
    print("pickup moved %\n", transform(game, pickup).position.x < 3);
}

count_with :: (game: *Game, $T: Type) -> s64 {
    total := 0;
    for view: query(*game.world, .[T]) total += column(view, T).count;
    return total;
}
END

scripting_demo_game_plays_headless :: (t: *Test) {
    project := make_script_project(
        "demo_build.jai", replace(DEMO_BUILD, "ENGINE", SCRIPTING_ENGINE_DIR,, temp),
        "demo_host.jai", replace(DEMO_HOST, "ENGINE", SCRIPTING_ENGINE_DIR,, temp));

    defer Scripting_Fs.remove_temp_dir(*project.dir);

    program := Scripting_Fs.join(project.dir.path, "demo");
    jaic := Scripting_Sys.environment_variable("JAIC");

    assert(jaic.count > 0, "JAIC names the compiler this test builds with: run the test with `jacket test`, which sets it");

    build := Scripting_Sys.run(jaic, Scripting_Fs.join(project.dir.path, "demo_build.jai"), "-no_color", "-", program);

    defer Scripting_Sys.free_run(*build);
    if !Scripting_Sys.succeeded(build) print("%\n%\n", build.out, build.err);

    assert(Scripting_Sys.succeeded(build));

    result := Scripting_Sys.run(program);

    defer Scripting_Sys.free_run(*result);
    expect(Scripting_Sys.succeeded(result), tprint("%: % %\n%", program, result.status, result.code, result.err));

    expect_equal(result.out, "score 1\nhurt true\nwalked true\nshapes 4\npickup moved true\n");
} @Test

// The editor runs from the file its next build replaces. On Windows a running program stands in that place.
scripting_installs_a_build_over_the_running_program :: (t: *Test) {
    folder, made := Scripting_Fs.make_temp_dir("jacket-install-");

    expect(!Scripting_Fs.failed(made));
    defer Scripting_Fs.remove_temp_dir(*folder);

    output := Scripting_Fs.join(folder.path, "editor.exe");
    next := Scripting_Fs.join(folder.path, "editor.next.exe");

    #if OS == .WINDOWS {
        expect(!Scripting_Fs.failed(Scripting_Fs.copy("C:/Windows/System32/PING.EXE", output)));

        process: Scripting_Process.Process;

        expect(Scripting_Sys.start_process(*process, output, "-n", "60", "127.0.0.1", capture_and_return_output = true));

        // Ends it before the folder it runs from is removed.
        defer {
            Scripting_Process.kill_process(*process);
            Scripting_Process.deinit(*process);
        }
    } else {
        expect(!Scripting_Fs.failed(Scripting_Fs.write_text(output, "old")));
    }

    expect(!Scripting_Fs.failed(Scripting_Fs.write_text(next, "new")));
    expect_equal(install_script_build(next, output), "");

    text, read := Scripting_Fs.read_text(output);

    defer Basic.free(text.data);

    expect(!Scripting_Fs.failed(read));
    expect_equal(text, "new");
} @Test
