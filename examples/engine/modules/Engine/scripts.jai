// Scripts: game code kept next to the assets, in a project's `scripts/` folder.
//
// A script is a `.jai` file that declares ordinary component structs noted `@Script` and, by
// convention, procedures named `start` and `update` whose first argument points to one of them:
//
// ```jai,no_run
// Rotator :: struct @Script {
//     speed: float = 90; @range(-720,720) // degrees per second
// }
//
// update :: (rotator: *Rotator, entity: Entity, game: *Game, dt: float) {
//     t := transform(game, entity);
//     t.rotation = quat_axis_angle(.{ 0, 1, 0 }, rotator.speed * dt * PI / 180) * t.rotation;
// }
// ```
//
// The program is built through `modules/Script_Build`, which finds those declarations and writes
// `register_scripts(game)`: one `add_script` call per script struct. Script components are plain
// components, so the inspector, the Component menu and scene files see them with no special case.
//
// `start` runs once per entity, before its first `update` of a play session. `update` runs every
// frame while the game plays (or steps). A struct noted `@Edit_Mode` also gets `update` while the
// editor is not playing, with the real frame time as `dt`.
//
// Scripts may change the world right away (spawn, despawn, add and remove components): each call
// gets its entity's data afresh. Within one call, though, adding or removing a component of the
// script's own entity moves its data, so `self` is stale after that; `get` it again if needed.

// What `start` and `update` look like once `register_scripts` has wrapped them.
Script_Start :: #type (data: *void, entity: Entity, game: *Game);
Script_Update :: #type (data: *void, entity: Entity, game: *Game, dt: float);

// One script component: its type, where it is declared and its procedures.
Script_Info :: struct {
    type: Type;
    id: s32; // the component id
    name: string; // the struct's name
    file: string; // relative to the project, as the build saw it
    line: s32;
    start: Script_Start;
    update: Script_Update;
    edit_mode: bool; // `@Edit_Mode`: `update` also runs while the editor is not playing
    started: [..] u32; // per entity index, the generation `start` last ran for
    library: s32; // the hot-reloaded library that registered it (hot.jai); 0 for the program itself
}

// The scripts of a game and what they were built from.
Scripts :: struct {
    list: [..] Script_Info;
    project: string; // the folder the scripts were found in when the program was built
    stamp: u64; // `scripts_stamp` of the sources the program was built from
    editing: bool; // the last frame was in the edit view: the next play session starts afresh
    last_real_time: float64;
}

// The game's scripts, made (with the system that runs them) on first use.
scripts_of :: (game: *Game) -> *Scripts {
    found := cast(*Scripts) find_service(game, "scripts");
    if found return found;

    scripts := New(Scripts);
    scripts.editing = true;
    add_service(game, "scripts", scripts, (game: *Game, data: *void) {
        scripts := cast(*Scripts) data;
        for *scripts.list array_free(it.started);
        array_free(scripts.list);
        Basic.free(scripts);
    });
    add_system(game, "scripts", .UPDATE, run_scripts, edit_mode = true);

    return scripts;
}

// Records what the scripts were built from. `register_scripts` calls it first.
set_script_source :: (game: *Game, project: string, stamp: u64) {
    scripts := scripts_of(game);
    scripts.project = project;
    scripts.stamp = stamp;
}

// Registers `type` as a script component with its procedures (either may be null). The generated
// `register_scripts` calls this; a game may call it too. Registering a type again replaces it. The
// result stays valid until the next `add_script`.
//
// ```jai
// Counter :: struct @Script {
//     ticks: s32;
// }
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// add_script(game, Counter, update = (data: *void, e: Entity, game: *Game, dt: float) {
//     (cast(*Counter) data).ticks += 1;
// });
// e := spawn_with(*game.world, Counter.{});
// for 1..3 tick(game, 1.0 / 60);
// assert(get(*game.world, e, Counter).ticks == 3);
// ```
add_script :: (game: *Game, type: Type, file := "", line: s32 = 0, start: Script_Start = null, update: Script_Update = null) -> *Script_Info {
    scripts := scripts_of(game);
    info := component_info_of(type);

    script := find_script(game, info.name);

    if !script script = array_add(*scripts.list);

    script.type = type;
    script.id = info.id;
    script.name = info.name;
    if script.library Basic.free(script.file.data); // a library's copy

    script.file = ifx hot_link then copy_string(file) else file; // a library's literals go with it
    script.library = hot_generation;
    script.line = line;
    script.start = start;
    script.update = update;
    script.edit_mode = false;
    for (cast(*Type_Info_Struct) type).notes if it == "Edit_Mode" script.edit_mode = true;

    script.started.count = 0;

    return script;
}

// The script whose component has this name, or null.
find_script :: (game: *Game, name: string) -> *Script_Info {
    scripts := cast(*Scripts) find_service(game, "scripts");
    if !scripts return null;

    for *scripts.list if it.name == name return it;
    return null;
}

// Whether a registered component type is a script.
is_script :: (game: *Game, info: *Component_Info) -> bool {
    return info != null && find_script(game, info.name) != null;
}

#scope_module

run_scripts :: (game: *Game) {
    scripts := scripts_of(game);
    simulating := game.state == .PLAYING || game.step_requested;

    real_dt := cast(float) min(game.time.real_time - scripts.last_real_time, 0.1);

    scripts.last_real_time = game.time.real_time;

    if !simulating {
        if game.state != .EDITING return; // paused: nothing runs, and the session goes on

        scripts.editing = true;
        for *scripts.list if it.edit_mode && it.update run_script_updates(game, it, real_dt);
        return;
    }

    // A new play session: every component starts again.
    if scripts.editing {
        scripts.editing = false;
        for *scripts.list it.started.count = 0;
    }

    dt := game.time.dt;
    if game.state != .PLAYING dt = game.time.fixed_dt; // a step

    for *scripts.list {
        if it.start run_script_starts(game, it);
        if it.update run_script_updates(game, it, dt);
    }
}

// The entities that have the script's component now, in temporary storage: a script may change the
// world's structure while the list is walked.
script_entities :: (world: *World, script: *Script_Info) -> [..] Entity {
    list: [..] Entity;
    list.allocator = temp;

    for view: query(world, .[script.type]) {
        for entities(view) array_add(*list, it);
    }

    return list;
}

run_script_starts :: (game: *Game, script: *Script_Info) {
    world := *game.world;
    id := script.id;

    for e: script_entities(world, script) {
        if e.index < cast(u32) script.started.count && script.started[e.index] == e.generation continue;

        if e.index >= cast(u32) script.started.count array_resize(*script.started, e.index + 1);

        script.started[e.index] = e.generation;

        data := component_pointer(world, e, id);
        if data script.start(data, e, game);
    }
}

run_script_updates :: (game: *Game, script: *Script_Info, dt: float) {
    world := *game.world;
    id := script.id;

    list := script_entities(world, script);

    for e: list {
        data := component_pointer(world, e, id);
        if data script.update(data, e, game, dt);
    }

    count(.ENTITIES_UPDATED, list.count);
}

#scope_file

Basic :: #import "Basic";
