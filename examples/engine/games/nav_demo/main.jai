// Navigation: a procedural level (floor, walls, a ramp up to a platform) and a crowd that walks to
// random points. Click the floor to send everyone there; N shows the navmesh, Esc quits.
// Build with `jaic main.jai -exe nav_demo` from this folder.
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import,dir "../../modules/Engine";
#import,dir "../../modules/Engine_Math";

AGENTS :: 24;

Wanderer :: struct {
    arrived_for: float; // seconds since it got where it was going
}

// A solid block (a collider) of `size` centered at `position`. Walls are not walkable on top.
block :: (game: *Game, position: Vec3, size: Vec3, color: Color, walkable := false) {
    e := spawn_shape(game, .BOX, position, color = color, roughness = 0.8, scale = size);
    add(*game.world, e, Collider.{ size = .{ 1, 1, 1 } });
    if !walkable add(*game.world, e, Nav_Surface.{ area = 0 });
}

// A ramp rising along +x from `from` over `length`, up to `height`, as a tilted box.
ramp :: (game: *Game, from: Vec3, length: float, height: float, width: float) {
    angle := datan2(height, length);
    run := sqrt(length * length + height * height);
    thickness := 0.4;
    normal := Vec3.{ -dsin(angle), dcos(angle), 0 };
    middle := from + Vec3.{ length * 0.5, height * 0.5, 0 } - normal * (thickness * 0.5);
    e := spawn_shape(game, .BOX, middle, color = .{ 0.6, 0.5, 0.4, 1 }, roughness = 0.8, scale = .{ run, thickness, width });
    get(*game.world, e, Transform).rotation = quat_axis_angle(.{ 0, 0, 1 }, angle);
    add(*game.world, e, Collider.{ size = .{ 1, 1, 1 } });
}

// The point on the ground (y = 0) under the mouse, if the pointer is over it.
mouse_ground :: (game: *Game, point: *Vec3) -> bool {
    camera_entity := main_camera(game);
    t := transform(game, camera_entity);
    camera := get(*game.world, camera_entity, Camera);

    ndc := Vec2.{ game.input.mouse.x / game.view_size.x * 2 - 1, 1 - game.input.mouse.y / game.view_size.y * 2 };
    half_height := tan(camera.fov * (PI / 180) * 0.5);
    aspect := game.view_size.x / game.view_size.y;
    direction := t.rotation * Vec3.{ ndc.x * half_height * aspect, ndc.y * half_height, -1 };

    hit, found := raycast_navmesh(game, t.position, direction);

    point.* = hit;

    return found;
}

main :: () {
    if !run_game(.{ title = "Navigation" }, (game: *Game) {
        spawn_camera(game, .{ 0, 24, 18 }, look_at = .{ 0, 0, 2 });
        spawn_sun(game);

        service := enable_navigation(game);
        service.debug_flags = .PATHS;

        // The level: 40 x 40 floor, a wall with a gap, a pillar, and a platform reached by a ramp.
        block(game, .{ 0, -0.5, 0 }, .{ 40, 1, 40 }, .{ 0.35, 0.4, 0.35, 1 }, walkable = true);
        block(game, .{ -4, 1, -2 }, .{ 1, 2, 16 }, .{ 0.7, 0.7, 0.75, 1 });
        block(game, .{ 6, 1, 6 }, .{ 3, 2, 3 }, .{ 0.7, 0.7, 0.75, 1 });
        block(game, .{ 14, 0.5, -10 }, .{ 8, 1, 8 }, .{ 0.5, 0.55, 0.7, 1 }, walkable = true);
        ramp(game, .{ 4, 0, -10 }, 6, 1, 3);

        bake_navmesh(game);

        // The crowd.
        for i: 0..AGENTS - 1 {
            x := -16.0 + cast(float) (i % 6) * 1.2;
            row := i / 6; // six to a row
            z := 8.0 + cast(float) row * 1.2;
            body := spawn_shape(game, .CAPSULE, .{ x, 0.9, z }, color = .{ 0.9, 0.5 + 0.02 * cast(float) i, 0.2, 1 }, scale = .{ 0.8, 0.9, 0.8 });

            add(*game.world, body, Nav_Agent.{ speed = 2.5 + 0.1 * cast(float) (i % 5), base_offset = 0.9 });
            add(*game.world, body, Wanderer.{});
        }

        spawn_text(game, "Click: send the crowd there. N: show the navmesh. Esc: quit", .{ 16, 16, 0 });

        add_system(game, "wander", .UPDATE, (game: *Game) {
            input := *game.input;
            if key_pressed(input, .ESCAPE) || key_pressed(input, .PAD_BACK) game.quit = true;

            service := navigation(game);

            if key_pressed(input, .N) {
                service.debug_flags = ifx service.debug_flags & .POLYGONS then Nav.Nav_Debug_Flags.PATHS else Nav.Nav_Debug_Flags.PATHS | .POLYGONS | .BOUNDARIES | .OFF_MESH;
            }

            click: Vec3;
            clicked := key_pressed(input, .MOUSE_LEFT) && mouse_ground(game, *click);

            for view: query(*game.world, .[Nav_Agent, Wanderer]) {
                agents := column(view, Nav_Agent);
                wanderers := column(view, Wanderer);

                for *agent: agents {
                    w := *wanderers[it_index];

                    if clicked {
                        row := it_index / 5; // a grid of five to a row around the click

                        agent.destination = click + Vec3.{ cast(float) (it_index % 5) - 2, 0, cast(float) row - 2 } * 0.8;
                        agent.has_destination = true;
                        w.arrived_for = -100;
                        continue;
                    }

                    // Arrived (or it had nowhere to go): wait a moment, then pick a new place.
                    if agent.status == .ARRIVED || agent.status == .UNREACHABLE || !agent.has_destination {
                        w.arrived_for += game.time.dt;
                        if w.arrived_for > 1 + 0.1 * cast(float) (it_index % 7) {
                            point, ok := random_nav_point(game);
                            if ok {
                                agent.destination = point;
                                agent.has_destination = true;
                            }

                            w.arrived_for = 0;
                        }
                    }
                }
            }
        });
    }) exit(1);
}
