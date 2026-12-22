// Arena: the gameplay shared by the window client (main.jai), the dedicated server (server.jai) and the tests.
//
// Players walk around a walled square and push physics balls at each other. The server owns everything: it runs the
// physics world, spawns a ball when a player fires, decides who was hit and tells everyone the new score with an RPC.
// Clients predict only their own player (`arena_move` is the `net_predict` hook, run by both ends) and interpolate the
// rest, balls included, from the replicated `Transform`.
//
// Usage from an entry point:
//
//     arena_register();                                  // before hosting or joining, on both ends
//     net := net_host(game, arena_config(.{ port = 7777 }));   // or net_join(game, address, arena_config(.{}))
//     arena_setup(game, net, visuals = true);            // systems, level, RPC, input and prediction

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import,dir "../../modules/Engine_Math";
#import,dir "../../modules/Engine";
#import,dir "../../modules/Net";

// Half the side of the floor; walls stand just outside.
ARENA_HALF :: 12.0;
PLAYER_SPEED :: 7.0;
BALL_SPEED :: 14.0;
FIRE_COOLDOWN :: 0.35;
HIT_RADIUS :: 0.9;
SPAWN_RING :: 6.0;
PLAYER_HEIGHT :: 0.9;

// A player. The entity also has `Networked` (whose `owner` is the client) and a `Transform`.
Arena_Player :: struct @Replicated {
    facing: Vec2 = .{ 0, 1 }; // where a shot goes (x, z)
    cooldown: float; // seconds until the next shot
}

// A ball in flight or at rest, spawned by the server. `owner` is the client that fired it.
Arena_Ball :: struct @Replicated {
    owner: u32;
}

// What the server remembers about a ball and clients never see.
Arena_Ball_State :: struct {
    left: float; // seconds to live
    age: float;
    launch: Vec3; // velocity to give once the body exists
    launched: bool;
}

// The payload of the "score" RPC: client `client` now has `score` points.
Arena_Score :: struct {
    client: u32;
    score: s32;
}

// Per-game state, kept as a service named "arena".
Arena :: struct {
    net: *Net;
    visuals: bool;
    scores: [..] Arena_Score;
    ball_ttl: float = 4;
    shots: s64;
    hits: s64;
    hud: Entity;
    hud_text: string;
}

// Makes Net know the arena's components. Call it on every end before `net_host` or `net_join`.
arena_register :: () {
    net_replicate(Arena_Player, Arena_Ball);
}

// The config an arena server or client needs: players are spawned when they connect.
arena_config :: (config: Net_Config) -> Net_Config {
    result := config;
    result.on_client_connected = arena_spawn_player;
    return result;
}

// Sets up one end of the arena: the service, level, systems, RPC, prediction and input.
arena_setup :: (game: *Game, net: *Net, visuals := false) {
    arena := New(Arena);
    arena.net = net;
    arena.visuals = visuals;
    add_service(game, "arena", arena, (game: *Game, data: *void) {
        arena := cast(*Arena) data;
        array_free(arena.scores);
        free(arena.hud_text.data);
        free(arena);
    });

    rpc_register(net, "score", Arena_Score, arena_on_score);
    net_predict(net, arena_move);
    net_input(net, arena_input);

    if net_is_server(net) {
        enable_physics(game);
        add_system(game, "arena server", .FIXED_UPDATE, arena_server_step, 110);
    }

    arena_build_level(game, net_is_server(net), visuals);

    if visuals {
        add_system(game, "arena visuals", .UPDATE, arena_visuals, 900);
        arena.hud = spawn_text(game, "", .{ 16, 16, 0 }, 22);
    }
}

// The arena state of a game, or null.
arena_of :: (game: *Game) -> *Arena {
    return cast(*Arena) find_service(game, "arena");
}

// Where client `client` starts: the corners of a ring, facing the middle.
arena_spawn_point :: (client: u32) -> Vec3 {
    slot := cast(s64) (client - 1);
    directions := Vec2.[.{ -1, 0 }, .{ 1, 0 }, .{ 0, -1 }, .{ 0, 1 }];
    direction := directions[slot % 4];
    return Vec3.{ direction.x * SPAWN_RING, PLAYER_HEIGHT, direction.y * SPAWN_RING };
}

// The server spawns a player for each client that joins.
arena_spawn_player :: (net: *Net, client: u32) {
    at := arena_spawn_point(client);
    facing := Vec2.{ -at.x, -at.z };
    spawn_with(*net.game.world, Transform.{ position = at, scale = Vec3.{ 0.8, 0.9, 0.8 } },
               Arena_Player.{ facing = normalize_or_zero(facing) }, Networked.{ owner = client });
}

// The movement and firing of one player for one fixed step. Runs on the server (the authority) and on the owning
// client (prediction), so both must do the same arithmetic.
arena_move :: (game: *Game, e: Entity, command: *Input_Command) {
    transform := get(*game.world, e, Transform);
    player := get(*game.world, e, Arena_Player);

    if !transform || !player return;

    dt := game.time.fixed_dt;
    direction := command.move;

    if length(direction) > 1 direction = normalize_or_zero(direction);

    limit := ARENA_HALF - 0.6;

    transform.position.x = clamp(transform.position.x + direction.x * PLAYER_SPEED * dt, -limit, limit);
    transform.position.z = clamp(transform.position.z - direction.y * PLAYER_SPEED * dt, -limit, limit);
    if length(direction) > 0.1 player.facing = normalize(Vec2.{ direction.x, -direction.y });

    player.cooldown = max(player.cooldown - dt, 0);

    if action_down(command, 0) && player.cooldown <= 0 {
        player.cooldown = FIRE_COOLDOWN;
        net := net_of(game);
        if net && net_is_server(net) arena_fire(game, e);
    }
}

// Reads the keyboard: WASD to move, space or the left mouse button to fire.
arena_input :: (game: *Game, command: *Input_Command) {
    input := *game.input;
    command.move = wasd(input);
    if key_down(input, .SPACE) || key_down(input, .MOUSE_LEFT) || key_down(input, .PAD_A) command.actions |= 1;
}

// Server: launches a ball from `shooter` along the way it faces.
arena_fire :: (game: *Game, shooter: Entity) {
    arena := arena_of(game);
    transform := get(*game.world, shooter, Transform);
    player := get(*game.world, shooter, Arena_Player);
    owner := get(*game.world, shooter, Networked);
    direction := Vec3.{ player.facing.x, 0, player.facing.y };

    start := transform.position + direction * 1.0;
    start.y = 0.5;

    spawn_with(*game.world, Transform.{ position = start, scale = Vec3.{ 0.5, 0.5, 0.5 } },
               Rigid_Body.{ restitution = 0.7, friction = 0.3, linear_damping = 0.4, angular_damping = 0.4 },
               Collider.{ shape = .SPHERE, radius = 0.5 },
               Arena_Ball.{ owner = owner.owner },
               Arena_Ball_State.{ left = arena.ball_ttl, launch = direction * BALL_SPEED },
               Networked.{});
    arena.shots += 1;
}

// Server, after the physics step: gives new balls their speed, retires old ones and scores hits.
arena_server_step :: (game: *Game) {
    dt := game.time.fixed_dt;

    Target :: struct {
        entity: Entity;
        client: u32;
        position: Vec3;
    }

    targets: [..] Target;
    targets.allocator = temp;

    for view: query(*game.world, .[Arena_Player, Networked, Transform]) {
        networked := column(view, Networked);
        transforms := column(view, Transform);
        for entities(view) array_add(*targets, .{ it, networked[it_index].owner, transforms[it_index].position });
    }

    finished: [..] Entity;
    finished.allocator = temp;

    for view: query(*game.world, .[Arena_Ball, Arena_Ball_State, Transform]) {
        balls := column(view, Arena_Ball);
        states := column(view, Arena_Ball_State);
        transforms := column(view, Transform);

        for e, i: entities(view) {
            state := *states[i];
            state.left -= dt;
            state.age += dt;

            if !state.launched {
                set_linear_velocity(game, e, state.launch);
                state.launched = true;
            }

            spent := state.left <= 0 || transforms[i].position.y < -5;

            if !spent && state.age > 0.1 {
                for target: targets {
                    if target.client == balls[i].owner continue;

                    dx := target.position.x - transforms[i].position.x;
                    dz := target.position.z - transforms[i].position.z;

                    if dx * dx + dz * dz > HIT_RADIUS * HIT_RADIUS continue;

                    arena_score(game, balls[i].owner);
                    victim := get(*game.world, target.entity, Transform);
                    victim.position = arena_spawn_point(target.client);
                    spent = true;
                    break;
                }
            }

            if spent array_add(*finished, e);
        }
    }

    for finished despawn(*game.world, it);
}

// Server: one more point for `client`, announced to every client.
arena_score :: (game: *Game, client: u32) {
    arena := arena_of(game);
    arena.hits += 1;
    points := arena_points(arena, client) + 1;

    arena_set_score(arena, client, points);
    rpc_send(arena.net, "score", Arena_Score.{ client, points }, RPC_ALL);
}

// A client learns a new score from the server.
arena_on_score :: (game: *Game, sender: u32, message: *Arena_Score) {
    arena_set_score(arena_of(game), message.client, message.score);
}

// The points of a client (0 if it has none yet).
arena_points :: (arena: *Arena, client: u32) -> s32 {
    for arena.scores if it.client == client return it.score;
    return 0;
}

arena_set_score :: (arena: *Arena, client: u32, score: s32) {
    for *arena.scores if it.client == client {
        it.score = score;
        return;
    }

    array_add(*arena.scores, .{ client, score });
}

// Builds the floor and walls: collision bodies on the server, meshes where there is a window.
arena_build_level :: (game: *Game, server: bool, visuals: bool) {
    side := ARENA_HALF * 2 + 4;
    thickness := 1.0;

    if server {
        spawn_with(*game.world, Transform.{ position = Vec3.{ 0, -thickness / 2, 0 } }, Rigid_Body.{ kind = .STATIC },
                   Collider.{ size = Vec3.{ side, thickness, side } });

        for 0..3 {
            along_x := it < 2;
            sign := ifx it % 2 == 0 then 1.0 else -1.0;
            offset := (ARENA_HALF + thickness / 2) * sign;
            position := ifx along_x then Vec3.{ offset, 1, 0 } else Vec3.{ 0, 1, offset };
            size := ifx along_x then Vec3.{ thickness, 2, side } else Vec3.{ side, 2, thickness };

            spawn_with(*game.world, Transform.{ position = position }, Rigid_Body.{ kind = .STATIC }, Collider.{ size = size });
        }
    }

    if visuals {
        spawn_camera(game, Vec3.{ 0, 27, 16 }, look_at = Vec3.{ 0, 0, 1 });
        spawn_sun(game);
        spawn_shape(game, .PLANE, color = .{ 0.30, 0.36, 0.32, 1 }, roughness = 0.9, scale = Vec3.{ side / 10, 1, side / 10 });

        for 0..3 {
            along_x := it < 2;
            sign := ifx it % 2 == 0 then 1.0 else -1.0;
            offset := (ARENA_HALF + thickness / 2) * sign;
            position := ifx along_x then Vec3.{ offset, 1, 0 } else Vec3.{ 0, 1, offset };
            scale := ifx along_x then Vec3.{ thickness, 2, side } else Vec3.{ side, 2, thickness };

            spawn_shape(game, .BOX, position, color = .{ 0.45, 0.45, 0.5, 1 }, scale = scale);
        }
    }
}

player_colors :: Color.[.{ 0.9, 0.3, 0.25, 1 }, .{ 0.25, 0.5, 0.95, 1 }, .{ 0.95, 0.8, 0.2, 1 }, .{ 0.3, 0.8, 0.4, 1 }];

// Client: gives replicated players and balls something to draw, keeps the score line, and quits on Escape.
arena_visuals :: (game: *Game) {
    arena := arena_of(game);

    if key_pressed(*game.input, .ESCAPE) || key_pressed(*game.input, .PAD_BACK) game.quit = true;

    needs: [..] Entity;
    needs.allocator = temp;

    for view: query(*game.world, .[Arena_Player, Networked]) {
        for entities(view) if !has(*game.world, it, Mesh_Renderer) array_add(*needs, it);
    }

    for needs {
        client := get(*game.world, it, Networked).owner;
        color := player_colors[cast(s64) client % player_colors.count];
        add(*game.world, it, Mesh_Renderer.{ mesh = shape_mesh(game, .CAPSULE), material = plain_material(game, color) });
    }

    needs.count = 0;

    for view: query(*game.world, .[Arena_Ball]) {
        for entities(view) if !has(*game.world, it, Mesh_Renderer) array_add(*needs, it);
    }

    for needs {
        add(*game.world, it, Mesh_Renderer.{ mesh = shape_mesh(game, .SPHERE),
                                             material = plain_material(game, .{ 0.95, 0.95, 0.95, 1 }, 0.3, 0.2) });
    }

    text := arena_hud_text(arena);
    if text != arena.hud_text {
        free(arena.hud_text.data);
        arena.hud_text = copy_string(text);
        label := get(*game.world, arena.hud, Text);
        label.text = intern(text);
    }
}

// The score line, or the connection state while not connected.
arena_hud_text :: (arena: *Arena) -> string {
    if arena.net.state != .CONNECTED return tprint("connecting to the server (%)...", arena.net.state);

    builder: String_Builder;
    builder.allocator = temp;
    print_to_builder(*builder, "WASD move, space fires, Esc quits.   You are player %.   ", arena.net.client_id);

    for arena.scores print_to_builder(*builder, "P%: %   ", it.client, it.score);

    return builder_to_string(*builder,, temp);
}

#if OS != .WASM #load "arena_lobby.jai";
