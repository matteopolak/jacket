// Put this on the camera. Click the ground and every agent walks there; N shows or hides the
// navigation mesh and each agent's path.
Crowd_Command :: struct @Script {
    show: bool;
}

update :: (command: *Crowd_Command, entity: Entity, game: *Game, dt: float) {
    input := *game.input;

    if key_pressed(input, .N) command.show = !command.show;

    navigation(game).debug_flags = ifx command.show then .POLYGONS | .PATHS | .AGENTS else Nav.Nav_Debug_Flags.{};

    if !key_pressed(input, .MOUSE_LEFT) return;

    place := world_transform(*game.world, entity);
    camera := get(*game.world, entity, Camera);

    if !camera return;

    // The pointer as a ray through the view, down onto the navigation mesh.
    ndc := Vec2.{ input.mouse.x / game.view_size.x * 2 - 1, 1 - input.mouse.y / game.view_size.y * 2 };
    half := tan(camera.fov * (PI / 180) * 0.5);
    direction := place.rotation * Vec3.{ ndc.x * half * game.view_size.x / game.view_size.y, ndc.y * half, -1 };

    point, found := raycast_navmesh(game, place.position, direction);

    if !found return;

    for view: query(*game.world, .[Nav_Agent]) {
        for entities(view) set_destination(game, it, point);
    }
}
