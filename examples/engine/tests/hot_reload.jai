// Hot reload: a project's scripts are built into a shared library with jaic, loaded into a headless game, changed,
// built again and swapped in. Component data moves to new layouts by field name. The tests count what happened (rows,
// ticks, systems); they never wait.

#import "Basic";
#import "String";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

Hot_Fs :: #import "Extensions/File";
Hot_Sys :: #import "Extensions/System";

HOT_ENGINE_DIR :: #run Hot_Fs.normalize(tprint("%/..", #filepath));

// The build file of a project: `jaic build.jai - <project> <folder> <library>` writes a library of that folder.
HOT_BUILD :: #string END
#import "Basic";
#import "Compiler";
#import,dir "ENGINE/modules/Script_Build";

#run {
    set_build_options_dc(.{ do_output = false });
    args := get_build_options().compile_time_command_line;
    root := "ENGINE/editor/script_root.jai"; // the program is the editor: lay `#Context` out as it does
    if !build_hot_library(.{ root = root, project = args[0], folder = args[1], output = args[2] }) exit(1);
}
END

#if OS == .WINDOWS HOT_LIBRARY_SUFFIX :: "dll";

else #if OS == .MACOS HOT_LIBRARY_SUFFIX :: "dylib";
else HOT_LIBRARY_SUFFIX :: "so";

// A project folder and how many libraries have been built in it.
Hot_Project :: struct {
    dir: Hot_Fs.Temp_Dir;
    builds: s32;
}

make_hot_project :: () -> Hot_Project {
    project: Hot_Project;
    dir, failure := Hot_Fs.make_temp_dir("jacket-hot-");

    assert(!Hot_Fs.failed(failure));
    project.dir = dir;

    text := replace(HOT_BUILD, "ENGINE", HOT_ENGINE_DIR,, temp);

    assert(!Hot_Fs.failed(Hot_Fs.write_text(Hot_Fs.join(dir.path, "build.jai"), text)));

    return project;
}

// Writes `source` as the one file of the project's folder.
write_hot_source :: (project: *Hot_Project, folder: string, source: string) {
    directory := Hot_Fs.join(project.dir.path, folder);

    Hot_Fs.make_dir(directory, parents = true);
    assert(!Hot_Fs.failed(Hot_Fs.write_text(Hot_Fs.join(directory, "game.jai"), source)));
}

// Writes `source` as the project's one script file (`folder` is "scripts" or "editor") and builds a library from it,
// under a name no earlier build used. Returns its path, or "" after printing the compiler's complaint.
build_hot_library_from :: (project: *Hot_Project, folder: string, source: string) -> string {
    write_hot_source(project, folder, source);

    project.builds += 1;

    library := Hot_Fs.join(project.dir.path, tprint("library-%.%", project.builds, HOT_LIBRARY_SUFFIX));
    jaic := Hot_Sys.environment_variable("JAIC");

    assert(jaic.count > 0, "JAIC names the compiler this test builds with: run the test with `jacket test`, which sets it");

    result := Hot_Sys.run(jaic, Hot_Fs.join(project.dir.path, "build.jai"), "-no_color", "-", project.dir.path, folder, library);

    defer Hot_Sys.free_run(*result);

    if !Hot_Sys.succeeded(result) {
        print("%\n", result.out);
        return "";
    }

    return library;
}

build_scripts :: (project: *Hot_Project, source: string) -> string {
    return build_hot_library_from(project, "scripts", source);
}

hot_headless :: () -> *Game {
    game := create_game(.{ window = false, threads = 0 });
    register_builtin_components();
    return game;
}

// A component the program does not know at compile time: its registry entry, by name.
hot_component :: (name: string) -> *Component_Info {
    info := find_component(name);

    assert(info != null, tprint("no component %", name));

    return info;
}

// Where a field of an entity's component lives.
hot_field :: (game: *Game, entity: Entity, component: string, field: string) -> *void {
    info := hot_component(component);
    member := find_member(info.info, field);

    assert(member != null, tprint("% has no field %", component, field));

    data := component_pointer(*game.world, entity, info.id);

    assert(data != null, tprint("entity has no %", component));

    return data + member.offset_in_bytes;
}

hot_float :: (game: *Game, entity: Entity, component: string, field: string) -> float {
    return (cast(*float) hot_field(game, entity, component, field)).*;
}

hot_int :: (game: *Game, entity: Entity, component: string, field: string) -> s32 {
    return (cast(*s32) hot_field(game, entity, component, field)).*;
}

// Gives the entity the component with its defaults.
hot_add :: (game: *Game, entity: Entity, component: string) {
    add_raw(*game.world, entity, hot_component(component).id, null);
}

// Reloads and says why when it did not work.
reload_ok :: (game: *Game, slot: string, library: string) -> Hot_Reload_Result {
    result := reload_library(game, slot, library);

    if result.status == .FAILED || result.status == .NONE print("reload: %\n", result.message);

    return result;
}

log_contains :: (text: string) -> bool {
    for log_entries if contains(it.text, text) return true;
    return false;
}

// --- The scripts of the tests ---

HOT_V1 :: #string END
Health :: struct @Script {
    hp: float = 100;
    armor: s32 = 3;
}

Visits :: struct @Script {
    starts: s32;
    updates: s32;
}

start :: (visits: *Visits, entity: Entity, game: *Game) {
    visits.starts += 1;
    log("visits started");
}

update :: (visits: *Visits, entity: Entity, game: *Game, dt: float) {
    visits.updates += 1;
}

update :: (health: *Health, entity: Entity, game: *Game, dt: float) {
    health.hp += 1;
}
END

// `hp` moved, `armor` is gone, `max_hp` is new; the update adds 10.
HOT_V2 :: #string END
Health :: struct @Script {
    max_hp: float = 150;
    hp: float = 100;
}

Visits :: struct @Script {
    starts: s32;
    updates: s32;
}

start :: (visits: *Visits, entity: Entity, game: *Game) {
    visits.starts += 1;
}

update :: (visits: *Visits, entity: Entity, game: *Game, dt: float) {
    visits.updates += 1;
}

update :: (health: *Health, entity: Entity, game: *Game, dt: float) {
    health.hp += 10;
}
END

// `hp` is an integer now: the type changed, so its data cannot carry over. `armor` is untouched.
HOT_V3 :: #string END
Health :: struct @Script {
    hp: s32 = 7;
    armor: s32 = 3;
}
END

// Visits is gone; Health is back as in the first version.
HOT_V4 :: #string END
Health :: struct @Script {
    hp: float = 100;
    armor: s32 = 3;
}
END

// Prints a number through the context's print style, which the program sets before it ticks.
HOT_PRINTS :: #string END
Counter :: struct @Script {
    n: s32 = 255;
    ui: s64;
    reactive: s64;
    scheduler: s64;
}

update :: (counter: *Counter, entity: Entity, game: *Game, dt: float) {
    counter.n += 1;
    counter.ui = cast(s64) cast(*void) context.ui;
    counter.reactive = cast(s64) cast(*void) context.reactive;
    counter.scheduler = cast(s64) cast(*void) context.io_scheduler;
    log("counter is %", counter.n);
}
END

// --- Tests ---

hot_reload_loads_a_library_and_runs_its_scripts :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    game := hot_headless();

    defer destroy_game(game);

    library := build_scripts(*project, HOT_V1);

    expect(library.count > 0);

    result := reload_ok(game, "scripts", library);

    expect_equal(result.status, Hot_Reload_Status.RELOADED);
    expect(hot_loaded(game, "scripts"));
    expect(!log_contains("visits started"));

    // The library's components are registered in the program's registry under their own ids.
    health := hot_component("Health");

    expect(health.owner != 0);
    expect_equal(health.size, 8);
    expect(find_script(game, "Health") != null);

    entity := spawn(*game.world);

    hot_add(game, entity, "Health");
    hot_add(game, entity, "Visits");

    expect_equal(hot_float(game, entity, "Health", "hp"), 100.0);
    expect_equal(hot_int(game, entity, "Health", "armor"), 3);

    for 1..3 tick(game, 1.0 / 60);

    // `start` ran once, `update` three times, and what the library logged reached the program's log.
    expect_equal(hot_int(game, entity, "Visits", "starts"), 1);
    expect_equal(hot_int(game, entity, "Visits", "updates"), 3);
    expect_equal(hot_float(game, entity, "Health", "hp"), 103.0);
    expect(log_contains("visits started"));
} @Test

// The library and the program lay `#Context` out alike, whichever module each imports first: the members the program
// sets (`print_style`, here printing integers in base 16, and three pointers) are the ones the library reads.
hot_reload_library_reads_the_context_the_program_set :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    game := hot_headless();

    defer destroy_game(game);

    expect_equal(reload_ok(game, "scripts", build_scripts(*project, HOT_PRINTS)).status, Hot_Reload_Status.RELOADED);

    entity := spawn(*game.world);

    hot_add(game, entity, "Counter");

    // Three pointer members whose places swap if the two sides order them differently.
    ui, reactive, scheduler: s64;

    styled := context;
    styled.print_style.default_format_int.base = 16;
    styled.ui = cast(type_of(styled.ui)) *ui;
    styled.reactive = cast(type_of(styled.reactive)) *reactive;
    styled.io_scheduler = cast(type_of(styled.io_scheduler)) *scheduler;

    push_context styled {
        tick(game, 1.0 / 60);
    }

    expect_equal(hot_int(game, entity, "Counter", "n"), 256);
    expect(log_contains("counter is 100"));
    expect_equal((cast(*s64) hot_field(game, entity, "Counter", "ui")).*, cast(s64) *ui);
    expect_equal((cast(*s64) hot_field(game, entity, "Counter", "reactive")).*, cast(s64) *reactive);
    expect_equal((cast(*s64) hot_field(game, entity, "Counter", "scheduler")).*, cast(s64) *scheduler);
} @Test

// A library built without the editor's modules adds fewer `#add_context` members, so its `#Context` differs from the
// program's: it is refused rather than run reading the context at the wrong places.
hot_reload_refuses_a_library_with_another_context :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    text := replace(HOT_BUILD, "root := \"ENGINE/editor/script_root.jai\";", "root := \"\";",, temp);

    text = replace(text, "ENGINE", HOT_ENGINE_DIR,, temp);
    assert(!Hot_Fs.failed(Hot_Fs.write_text(Hot_Fs.join(project.dir.path, "build.jai"), text)));

    game := hot_headless();

    defer destroy_game(game);

    library := build_scripts(*project, "Plain :: struct @Script { value: s32 = 1; }\n");

    expect(library.count > 0);
    expect_equal(reload_library(game, "scripts", library).status, Hot_Reload_Status.FAILED);
} @Test

// The registry outlives a game and its libraries: what it holds about a closed library's component is the program's.
hot_reload_forgets_a_destroyed_games_library :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    library := build_scripts(*project, "Leftover :: struct @Script { value: s32 = 1; }\n");

    expect(library.count > 0);

    first := hot_headless();

    reload_ok(first, "scripts", library);
    destroy_game(first);

    entry := hot_component("Leftover");

    expect(entry.retired);
    expect_equal(entry.name, "Leftover");

    second := hot_headless();

    defer destroy_game(second);

    reload_ok(second, "scripts", library);
    expect(!hot_component("Leftover").retired);
} @Test

hot_reload_moves_data_to_the_new_layout_by_field_name :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    game := hot_headless();

    defer destroy_game(game);

    expect_equal(reload_ok(game, "scripts", build_scripts(*project, HOT_V1)).status, Hot_Reload_Status.RELOADED);

    // More rows than one table chunk holds, in two tables.
    plain: [40] Entity;
    moving: [3] Entity;

    for *plain {
        it.* = spawn(*game.world);
        hot_add(game, it.*, "Health");
        hot_add(game, it.*, "Visits");
        (cast(*float) hot_field(game, it.*, "Health", "hp")).* = cast(float) it_index;
        (cast(*s32) hot_field(game, it.*, "Health", "armor")).* = 1000 + cast(s32) it_index;
    }

    for *moving {
        it.* = spawn_with(*game.world, Transform.{});
        hot_add(game, it.*, "Health");
        (cast(*float) hot_field(game, it.*, "Health", "hp")).* = 500 + cast(float) it_index;
    }

    for 1..2 tick(game, 1.0 / 60);

    // Each `update` added one to every hp.
    expect_equal(hot_float(game, plain[5], "Health", "hp"), 7.0);
    expect_equal(hot_int(game, plain[5], "Health", "armor"), 1005);

    health_before := hot_component("Health").id;
    result := reload_ok(game, "scripts", build_scripts(*project, HOT_V2));

    expect_equal(result.status, Hot_Reload_Status.RELOADED);
    expect_equal(result.migrated, 1); // Health changed; Visits did not
    expect_equal(hot_component("Health").id, health_before);
    expect_equal(hot_component("Health").size, 8);

    // `hp` kept its value wherever it moved, `max_hp` is new and has its default, `armor` is gone.
    for plain {
        expect_equal(hot_float(game, it, "Health", "hp"), cast(float) it_index + 2);
        expect_equal(hot_float(game, it, "Health", "max_hp"), 150.0);
    }

    for moving {
        expect_equal(hot_float(game, it, "Health", "hp"), 502.0 + it_index);
        expect_equal(hot_float(game, it, "Health", "max_hp"), 150.0);
        expect(has_raw(*game.world, it, component_id(Transform)));
    }

    expect(find_member(hot_component("Health").info, "armor") == null);

    found := false;

    for result.notes if contains(it, "max_hp") && contains(it, "armor") found = true;

    expect(found);

    // The new `update` runs (adding ten), and `start` did not run a second time for entities that had started.
    for 1..2 tick(game, 1.0 / 60);

    expect_equal(hot_float(game, plain[0], "Health", "hp"), 22.0);
    expect_equal(hot_int(game, plain[0], "Visits", "starts"), 1);
    expect_equal(hot_int(game, plain[0], "Visits", "updates"), 4);

    // A new entity gets the new defaults.
    fresh := spawn(*game.world);

    hot_add(game, fresh, "Health");
    expect_equal(hot_float(game, fresh, "Health", "hp"), 100.0);
    expect_equal(hot_float(game, fresh, "Health", "max_hp"), 150.0);
} @Test

hot_reload_resets_fields_whose_type_changed_and_asks_for_a_restart :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    game := hot_headless();

    defer destroy_game(game);

    expect_equal(reload_ok(game, "scripts", build_scripts(*project, HOT_V1)).status, Hot_Reload_Status.RELOADED);

    entity := spawn(*game.world);

    hot_add(game, entity, "Health");
    (cast(*float) hot_field(game, entity, "Health", "hp")).* = 55;
    (cast(*s32) hot_field(game, entity, "Health", "armor")).* = 9;

    result := reload_ok(game, "scripts", build_scripts(*project, HOT_V3));

    expect_equal(result.status, Hot_Reload_Status.RESTART_NEEDED);

    // `armor` kept its value; `hp` changed type, so it holds the new default; the reason is in the notes.
    expect_equal(hot_int(game, entity, "Health", "armor"), 9);
    expect_equal(hot_int(game, entity, "Health", "hp"), 7);

    found := false;

    for result.notes if contains(it, "type changed for hp") found = true;

    expect(found);
    expect_equal(hot_state_of(game).status, Hot_Reload_Status.RESTART_NEEDED);
} @Test

hot_reload_removes_components_a_library_no_longer_declares :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    game := hot_headless();

    defer destroy_game(game);

    expect_equal(reload_ok(game, "scripts", build_scripts(*project, HOT_V1)).status, Hot_Reload_Status.RELOADED);

    entity := spawn(*game.world);
    other := spawn(*game.world);

    hot_add(game, entity, "Health");
    hot_add(game, entity, "Visits");
    hot_add(game, other, "Visits");

    visits := hot_component("Visits").id;
    scripts_before := scripts_of(game).list.count;

    result := reload_ok(game, "scripts", build_scripts(*project, HOT_V4));

    expect_equal(result.status, Hot_Reload_Status.RELOADED);
    expect(!has_raw(*game.world, entity, visits));
    expect(!has_raw(*game.world, other, visits));
    expect(has_raw(*game.world, entity, hot_component("Health").id));
    expect(hot_component("Visits").retired);
    expect_equal(scripts_of(game).list.count, scripts_before - 1);
    expect(find_script(game, "Visits") == null);

    // Visits comes back, with defaults, when a later version declares it again.
    result = reload_library(game, "scripts", build_scripts(*project, HOT_V1));

    expect_equal(result.status, Hot_Reload_Status.RELOADED);
    expect(!hot_component("Visits").retired);
    expect_equal(hot_component("Visits").id, visits);

    unloaded := unload_library(game, "scripts");

    expect_equal(unloaded.status, Hot_Reload_Status.RELOADED);
    expect(!hot_loaded(game, "scripts"));
    expect(!has_raw(*game.world, entity, hot_component("Health").id));
    expect(find_script(game, "Health") == null);
} @Test

hot_reload_failures_leave_the_running_library_alone :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    game := hot_headless();

    defer destroy_game(game);

    expect_equal(reload_ok(game, "scripts", build_scripts(*project, HOT_V1)).status, Hot_Reload_Status.RELOADED);

    entity := spawn(*game.world);

    hot_add(game, entity, "Health");

    // A path with no file, then a file that is no library.
    missing := reload_library(game, "scripts", Hot_Fs.join(project.dir.path, "missing"));

    expect_equal(missing.status, Hot_Reload_Status.FAILED);
    expect(contains(missing.message, "cannot load"));

    garbage := Hot_Fs.join(project.dir.path, tprint("garbage.%", HOT_LIBRARY_SUFFIX));

    assert(!Hot_Fs.failed(Hot_Fs.write_text(garbage, "not a library")));

    refused := reload_library(game, "scripts", garbage);

    expect_equal(refused.status, Hot_Reload_Status.FAILED);

    // A library without the entry point, and a script that does not compile, change nothing either.
    expect_equal(hot_state_of(game).status, Hot_Reload_Status.FAILED);
    expect(hot_loaded(game, "scripts"));

    broken := build_scripts(*project, "Health :: struct @Script { hp: float; }\nstart :: (h: *Health, e: Entity, game: *Game) { h.hp = \"full\"; }\n");

    expect_equal(broken, "");

    tick(game, 1.0 / 60);
    expect_equal(hot_float(game, entity, "Health", "hp"), 101.0);
} @Test

HOT_SYSTEM_V1 :: #string END
register_systems :: (game: *Game) {
    add_system(game, "hot-counter", .UPDATE, (game: *Game) {
        game.user_data = cast(*void) (cast(s64) game.user_data + 1);
    });
}
END

HOT_SYSTEM_V2 :: #string END
register_systems :: (game: *Game) {
    add_system(game, "hot-counter", .UPDATE, (game: *Game) {
        game.user_data = cast(*void) (cast(s64) game.user_data + 100);
    });
}
END

hot_reload_swaps_the_systems_a_library_added :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    game := hot_headless();

    defer destroy_game(game);

    scripts_of(game); // the scripts' own system is there before any library
    systems := game.systems.count;

    expect_equal(reload_ok(game, "scripts", build_scripts(*project, HOT_SYSTEM_V1)).status, Hot_Reload_Status.RELOADED);
    expect_equal(game.systems.count, systems + 1);

    for 1..3 tick(game, 1.0 / 60);

    expect_equal(cast(s64) game.user_data, 3);

    expect_equal(reload_ok(game, "scripts", build_scripts(*project, HOT_SYSTEM_V2)).status, Hot_Reload_Status.RELOADED);
    expect_equal(game.systems.count, systems + 1); // the old library's system went, the new one came

    for 1..3 tick(game, 1.0 / 60);

    expect_equal(cast(s64) game.user_data, 303);

    expect_equal(unload_library(game, "scripts").status, Hot_Reload_Status.RELOADED);
    expect_equal(game.systems.count, systems);

    for 1..2 tick(game, 1.0 / 60);

    expect_equal(cast(s64) game.user_data, 303);
} @Test

// Game code and editor plugins load side by side, each in its own slot, and are swapped on their own.
hot_reload_serves_the_scripts_and_editor_slots :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    game := hot_headless();

    defer destroy_game(game);

    scripts := build_hot_library_from(*project, "scripts", "Marker :: struct @Script { value: s32 = 1; }\n");
    editor := build_hot_library_from(*project, "editor", "Plugin_Note :: struct @Script { value: s32 = 2; }\n");

    expect_equal(reload_ok(game, "scripts", scripts).status, Hot_Reload_Status.RELOADED);
    expect_equal(reload_ok(game, "editor", editor).status, Hot_Reload_Status.RELOADED);
    expect(hot_component("Marker").owner != hot_component("Plugin_Note").owner);

    // Replacing one slot leaves the other as it is.
    again := build_hot_library_from(*project, "editor", "Plugin_Note :: struct @Script { value: s32 = 2; extra: s32 = 5; }\n");

    expect_equal(reload_ok(game, "editor", again).status, Hot_Reload_Status.RELOADED);
    expect(hot_loaded(game, "scripts"));
    expect(!hot_component("Marker").retired);
    expect_equal(hot_component("Plugin_Note").size, 8);
} @Test

// --- The editor's hook ---

// An editor on a headless game with the project open and its builds going through the test project's build file.
hot_editor :: (project: *Hot_Project, game: *Game) -> *Editor {
    ed := create_editor(game, null, null, .{ demo_scene = false });

    open_project(ed, project.dir.path);
    ed.scripts.build_file = copy_string(Hot_Fs.join(project.dir.path, "build.jai"));

    return ed;
}

close_hot_editor :: (ed: *Editor) {
    Basic.free(ed.scripts.build_file.data);
    close_editor(ed);
}

// One look at the watcher's flags and, when a folder changed, the build and swap that follow.
hot_editor_settle :: (ed: *Editor) {
    hot_tick(ed);
    poll_script_build(ed, wait = true);
}

editor_hot_reload_swaps_scripts_in_and_reports_it :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    write_hot_source(*project, "scripts", HOT_V1);

    game := hot_headless();

    defer destroy_game(game);

    ed := hot_editor(*project, game);

    defer close_hot_editor(ed);

    expect(enable_hot_reload(ed));
    hot_editor_settle(ed);

    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.RELOADED);
    expect_equal(ed.scripts.state, Script_State.UP_TO_DATE);
    expect(contains(hot_status_text(ed), "reloaded scripts"));
    expect(log_contains("Hot reload: reloaded scripts"));
    expect(find_component("Health") != null);

    // A folder that has not changed is not built again.
    reloads := ed.scripts.hot.reloads;

    ed.scripts.hot.changed[0] = true;
    hot_editor_settle(ed);
    expect_equal(ed.scripts.hot.reloads, reloads);

    // The watcher's callback says which folder a file changed in, and ignores what is not Jai.
    ed.scripts.hot.changed[0] = false;
    ed.scripts.hot.changed[1] = false;
    hot_file_changed(null, *Hot_Watch.File_Change.{ full_path = tprint("%/editor/plugin.jai", project.dir.path) }, ed);
    hot_file_changed(null, *Hot_Watch.File_Change.{ full_path = tprint("%/scripts/notes.txt", project.dir.path) }, ed);
    expect(!ed.scripts.hot.changed[0]);
    expect(ed.scripts.hot.changed[1]);
} @Test

editor_hot_reload_drops_undo_for_changed_layouts_and_keeps_the_rest :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    write_hot_source(*project, "scripts", HOT_V1);

    game := hot_headless();

    defer destroy_game(game);

    ed := hot_editor(*project, game);

    defer close_hot_editor(ed);

    expect(enable_hot_reload(ed));
    hot_editor_settle(ed);

    entity := spawn_with(*game.world, Transform.{});

    hot_add(game, entity, "Health");

    // Two edits: Transform's layout never changes, Health's does.
    position := find_field(struct_fields(type_info(Transform),, temp), "position");
    hp := find_field(struct_fields(hot_component("Health").info,, temp), "hp");

    set_field_vector(ed, component_target(entity, component_id(Transform)), position.*, .{ 2, 0, 0, 0 });
    set_field_number(ed, component_target(entity, hot_component("Health").id), hp.*, 30);
    set_field_vector(ed, component_target(entity, component_id(Transform)), position.*, .{ 3, 0, 0, 0 });
    expect_equal(ed.undo.done.count, 3);

    health := hot_component("Health");

    expect(copy_component(ed, entity, health));
    expect(can_paste_component(health));

    write_hot_source(*project, "scripts", HOT_V2);
    ed.scripts.hot.changed[0] = true;
    hot_editor_settle(ed);

    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.RELOADED);

    // The Health edit and the Transform edit before it are gone; the newest edit stays.
    expect_equal(ed.undo.done.count, 1);

    // Nor can the values copied from the old layout be pasted over the new one.
    expect(!can_paste_component(hot_component("Health")));
    expect_equal(hot_float(game, entity, "Health", "hp"), 30.0);
    expect_equal(hot_float(game, entity, "Health", "max_hp"), 150.0);
} @Test

// A default string is part of the library that declares the component: what components and undo steps hold of it
// has to stay readable once that library is unloaded, so it is the program's own interned copy.
editor_hot_reload_keeps_the_strings_of_the_library_it_unloads :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    write_hot_source(*project, "scripts", HOT_BADGE_V1);

    game := hot_headless();

    defer destroy_game(game);

    ed := hot_editor(*project, game);

    defer close_hot_editor(ed);

    expect(enable_hot_reload(ed));
    hot_editor_settle(ed);

    untouched := spawn_with(*game.world, Transform.{});
    edited := spawn_with(*game.world, Transform.{});

    hot_add(game, untouched, "Badge");
    hot_add(game, edited, "Badge");

    title := find_field(struct_fields(hot_component("Badge").info,, temp), "title");

    set_field_string(ed, component_target(edited, hot_component("Badge").id), title.*, "lord");

    write_hot_source(*project, "scripts", HOT_BADGE_V2);
    ed.scripts.hot.changed[0] = true;
    hot_editor_settle(ed);

    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.RELOADED);

    // Whether the value is the program's interned copy, not memory that went with the library.
    expect_kept :: (game: *Game, entity: Entity, value: string) {
        title := (cast(*string) hot_field(game, entity, "Badge", "title")).*;

        expect_equal(title, value);
        expect(title.data == intern(value).data);
    }

    expect_kept(game, untouched, "squire");
    expect(undo(ed));
    expect_kept(game, edited, "squire");
} @Test

HOT_BADGE_V1 :: #string END
Badge :: struct @Script {
    title: string = "squire";
}
END

// The same layout in another library.
HOT_BADGE_V2 :: #string END
Badge :: struct @Script {
    title: string = "squire";
}

update :: (badge: *Badge, entity: Entity, game: *Game, dt: float) {
}
END

// A slice's items are memory of their own: a default's are in the library, which takes them along when it goes.
editor_hot_reload_keeps_the_slices_of_the_library_it_unloads :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    write_hot_source(*project, "scripts", HOT_KIT_V1);

    game := hot_headless();

    defer destroy_game(game);

    ed := hot_editor(*project, game);

    defer close_hot_editor(ed);

    expect(enable_hot_reload(ed));
    hot_editor_settle(ed);

    entity := spawn_with(*game.world, Transform.{});

    hot_add(game, entity, "Kit");

    write_hot_source(*project, "scripts", HOT_KIT_V2);
    ed.scripts.hot.changed[0] = true;
    hot_editor_settle(ed);

    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.RELOADED);

    tags := (cast(*[] string) hot_field(game, entity, "Kit", "tags")).*;
    weights := (cast(*[] float) hot_field(game, entity, "Kit", "weights")).*;

    expect_equal(tags.count, 2);
    expect_equal(tags[0], "rope");
    expect_equal(tags[1], "lamp");
    expect_equal(weights.count, 1);
    expect_equal(weights[0], 1.5);
} @Test

// A step on a struct inside a library, as a plugin's settings are, goes with the library.
Hot_Knob :: struct {
    value: float;
}

editor_hot_reload_drops_the_steps_on_structs_of_the_library_it_unloads :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    write_hot_source(*project, "scripts", HOT_KIT_V1);

    game := hot_headless();

    defer destroy_game(game);

    ed := hot_editor(*project, game);

    defer close_hot_editor(ed);

    expect(enable_hot_reload(ed));
    hot_editor_settle(ed);

    entity := spawn_with(*game.world, Name.{ intern("box") }, Transform.{});

    hot_add(game, entity, "Kit");
    rename_entity(ed, entity, "crate");

    // The default's item is data of the library, like a plugin's global.
    knob := cast(*Hot_Knob) (cast(*[] float) hot_field(game, entity, "Kit", "weights")).data;
    value := 2.0;
    field := find_field(struct_fields(type_info(Hot_Knob),, temp), "value");

    expect(set_field_bytes(ed, raw_target(knob, "Knob"), field.*, .{ size_of(type_of(value)), cast(*u8) *value }));
    expect_equal(ed.undo.done.count, 2);

    write_hot_source(*project, "scripts", HOT_KIT_V2);
    ed.scripts.hot.changed[0] = true;
    hot_editor_settle(ed);

    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.RELOADED);
    expect_equal(ed.undo.done.count, 1);
    expect(undo(ed));
    expect_equal(name_of(*game.world, entity), "box");
} @Test

HOT_KIT_V1 :: #string END
Kit :: struct @Script {
    tags: [] string = .["rope", "lamp"];
    weights: [] float = .[1.5];
}
END

// The same layout in another library.
HOT_KIT_V2 :: #string END
Kit :: struct @Script {
    tags: [] string = .["rope", "lamp"];
    weights: [] float = .[1.5];
}

update :: (kit: *Kit, entity: Entity, game: *Game, dt: float) {
}
END

editor_hot_reload_restarts_the_play_session_when_data_cannot_carry_over :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    write_hot_source(*project, "scripts", HOT_V1);

    game := hot_headless();

    defer destroy_game(game);

    ed := hot_editor(*project, game);

    defer close_hot_editor(ed);

    expect(enable_hot_reload(ed));
    hot_editor_settle(ed);

    entity := spawn_with(*game.world, Name.{ intern("hero") }, Transform.{});

    hot_add(game, entity, "Health");

    editor_play(ed);
    expect(is_playing(ed));
    for 1..2 tick(game, 1.0 / 60);

    write_hot_source(*project, "scripts", HOT_V3);
    ed.scripts.hot.changed[0] = true;
    hot_editor_settle(ed);

    // The type of `hp` changed: the session started again from the scene as it was, and the console says why.
    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.RESTART_NEEDED);
    expect(is_playing(ed));
    expect(log_contains("restarted the play session"));
    expect(find_entity(*game.world, "hero").generation != 0);
} @Test

editor_hot_reload_reports_a_failed_build_and_keeps_the_running_library :: (t: *Test) {
    project := make_hot_project();

    defer Hot_Fs.remove_temp_dir(*project.dir);

    write_hot_source(*project, "scripts", HOT_V1);

    game := hot_headless();

    defer destroy_game(game);

    ed := hot_editor(*project, game);

    defer close_hot_editor(ed);

    expect(enable_hot_reload(ed));
    hot_editor_settle(ed);
    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.RELOADED);

    write_hot_source(*project, "scripts", "Health :: struct @Script { hp: float; }\nstart :: (h: *Health, e: Entity, game: *Game) { h.hp = \"full\"; }\n");
    ed.scripts.hot.changed[0] = true;
    hot_editor_settle(ed);

    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.FAILED);
    expect_equal(ed.scripts.state, Script_State.FAILED);
    expect(ed.scripts.errors.count > 0);
    expect(contains(ed.scripts.errors[0].file, "game.jai"));
    expect(hot_loaded(game, "scripts"));

    // The same broken sources are not built again until they change.
    ed.scripts.hot.changed[0] = true;
    hot_tick(ed);
    expect(!ed.scripts.building);
} @Test
