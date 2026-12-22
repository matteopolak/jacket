// The showcase's switchboard, one per scene. The number keys 1 to 7 jump to the scenes below, a
// controller's shoulder buttons step through them, and
// F1 and F2 draw the 3D and 2D physics worlds as wireframes. A scene change replaces the whole
// world, so it waits until the next frame has not started its scripts yet: the request is kept in
// a service and carried out by a system that runs before the scripts do.
Hub :: struct @Script {
    physics_lines: bool;
    physics_2d_lines: bool;
}

update :: (hub: *Hub, entity: Entity, game: *Game, dt: float) {
    input := *game.input;
    request := hub_request(game);

    keys :: Key.[._1, ._2, ._3, ._4, ._5, ._6, ._7];

    for key, i: keys {
        if key_pressed(input, key) && i < SCENES.count request.scene = SCENES[i];
    }

    step := 0;
    if key_pressed(input, .PAD_RIGHT_SHOULDER) step = 1;
    if key_pressed(input, .PAD_LEFT_SHOULDER) step = SCENES.count - 1;

    if step request.scene = SCENES[(request.shown + step) % SCENES.count];

    if key_pressed(input, .F1) hub.physics_lines = !hub.physics_lines;
    if key_pressed(input, .F2) hub.physics_2d_lines = !hub.physics_2d_lines;

    if physics(game) physics(game).debug_flags = ifx hub.physics_lines then .SHAPES | .CONTACTS | .JOINTS else Phys.Debug_Flags.{};
    if physics_2d(game) physics_2d(game).debug_flags = ifx hub.physics_2d_lines then .SHAPES | .CONTACTS | .JOINTS else P2.Debug_Flags2D.{};
}

#scope_file

// The scene files in `assets/`, in key order.
SCENES :: string.["main", "terrain", "physics", "town", "platformer", "netlab", "type"];

Hub_Request :: struct {
    scene: string; // the scene to load before the next frame, or empty
    shown: s64; // the place of the current scene in `SCENES`
}

// The request the hub keys write and the system reads. Made, with its system, on first use.
hub_request :: (game: *Game) -> *Hub_Request {
    found := cast(*Hub_Request) find_service(game, "showcase hub");
    if found return found;

    request := New(Hub_Request);

    add_service(game, "showcase hub", request, (game: *Game, data: *void) {
        free(data);
    });
    add_system(game, "showcase hub", .PRE_UPDATE, change_scene);

    return request;
}

change_scene :: (game: *Game) {
    request := cast(*Hub_Request) find_service(game, "showcase hub");
    if !request || !request.scene.count return;

    for SCENES if it == request.scene request.shown = it_index;

    path := tprint("%/%.scene.json", game.assets.root, request.scene);

    request.scene = "";

    clear(*game.world);

    loaded := load_scene_file(game, path);
    if !loaded.ok log("showcase: %", loaded.error, level = .ERROR);

    update_world_matrices(*game.world);

    // The new scene has its own ground.
    if navigation(game) bake_navmesh(game);
}
