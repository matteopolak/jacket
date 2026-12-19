// Loads every scene of the showcase with no window and no GPU, plays it for a fixed number of
// frames and checks that what the scene is for really happened: the pyramid fell, the crowd
// walked, a coin was collected, the replicated pickups reached a client. Frames are counted, never
// timed. It prints one line per scene and exits with a failure if any check did not hold.
//
//   jaic build_headless.jai          from this folder, then run .build/headless
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import,dir "../../../modules/Engine_Math";
#import,dir "../../../modules/Engine";
#import,dir "../../../modules/Net";

ASSETS :: #run tprint("%/../assets", #filepath);
DT :: 1.0 / 60;

failures: s64;
checks: s64;

check :: (what: string, condition: bool) {
    checks += 1;
    if condition return;

    failures += 1;
    print("  FAILED: %\n", what);
}

// A game set up the way the project's own program sets it up, with `scene` loaded.
open :: (scene: string) -> *Game {
    game := create_game(.{ window = false, threads = 0, asset_root = ASSETS });

    register_builtin_components();
    register_components(.[Networked]);
    enable_physics(game);
    enable_physics_2d(game);
    enable_navigation(game);
    enable_animation(game);
    register_scripts(game);

    loaded := load_scene_file(game, tprint("%/%.scene.json", ASSETS, scene));

    check(tprint("% loads without a warning (%)", scene, loaded.error), loaded.ok && loaded.warnings == 0);
    print("scene %: % entities\n", scene, entity_count(*game.world));

    return game;
}

play :: (game: *Game, frames: s64) {
    for 1..frames tick(game, DT);
}

count_of :: (game: *Game, $T: Type) -> s64 {
    total: s64;
    for view: query(*game.world, .[T]) total += column(view, T).count;
    return total;
}

gallery :: () {
    game := open("main");

    defer destroy_game(game);

    looks := count_of(game, Look);

    play(game, 120);

    check("every Look has a mesh to draw", count_of(game, Mesh_Renderer) >= looks);

    // A Look's material is named for its colour and finish, not for the numbers it was made from.
    gold := get(*game.world, find_named(game, "Gold 2"), Mesh_Renderer);
    other_gold := get(*game.world, find_named(game, "Gold 3"), Mesh_Renderer);
    gold_name := name_of(*game.assets.materials, gold.material);

    check(tprint("Gold 2's material is named \"Look #ffe39e rough 0.5 metal\" (%)", gold_name), gold_name == "Look #ffe39e rough 0.5 metal");
    check("Gold 2 and Gold 3 have materials of their own", gold.material != other_gold.material);
    check("the fire emitter exists", count_of(game, Particle_Emitter) == 3);
    check("the fire makes particles", particle_stats(game).spawned > 0);
    check("the pulse light is animated", count_of(game, Property_Animator) == 1);
    check("the ambience is playing", audio_stats(game).voices_started >= 3);

    // The number keys change scene.
    key_event(*game.input, ._3, true);
    play(game, 2);
    check("key 3 loads the physics scene", alive(*game.world, find_named(game, "Wrecking ball")));
}

land :: () {
    game := open("terrain");

    defer destroy_game(game);

    play(game, 30);

    check("the terrain grew trees", count_of(game, Editor_Only) >= 100);
    check("the terrain has a mesh and a collider", has(*game.world, find_named(game, "Land"), Collider));
}

playground :: () {
    game := open("physics");

    defer destroy_game(game);

    top := find_named(game, "Crate 4.0");
    top_start := world_position(*game.world, top);
    ball := find_named(game, "Wrecking ball");
    lift := find_named(game, "Lift");
    reach, rise: float;

    for 1..600 {
        play(game, 1);

        reach = max(reach, length(body_position(game, ball) - world_position(*game.world, find_named(game, "Rope anchor"))));
        rise = max(rise, body_position(game, lift).y);
    }

    check("physics ran", physics(game).steps >= 600);
    check("the rope, the chains and the door have joints", Phys.joint_count(physics(game).world) >= 20);
    check("the wrecking ball hangs on its rope", reach > 4 && reach < 5.5);
    check("a ball was fired", count_of(game, Lifetime) >= 1);
    check("the cannon knocked the top of the pyramid", length(world_position(*game.world, top) - top_start) > 0.1);
    check("the lift rose", rise > 2.5);
    check("a chain holds together", length(body_position(game, find_named(game, "Link 1.2")) - body_position(game, find_named(game, "Link 1.3"))) < 0.7);
}

town :: () {
    game := open("town");

    defer destroy_game(game);

    agent := find_named(game, "Citizen 0");
    start := world_position(*game.world, agent);

    play(game, 900);

    check("the navigation mesh was baked", navigation(game).baked);
    check("the crowd has agents", crowd_stats(game).agents >= 20);
    check("a citizen walked", length(world_position(*game.world, agent) - start) > 3);
}

platformer :: () {
    game := open("platformer");

    defer destroy_game(game);

    hero := find_named(game, "Hero");
    start := world_position(*game.world, hero);

    play(game, 30);
    check("the hero stands on the ground", get(*game.world, hero, Hero_2D).grounded);

    key_event(*game.input, .D, true);
    play(game, 60);
    check("the hero ran right", body_position_2d(game, hero).x > start.x + 3.0);
    check("the hero collected a coin", get(*game.world, hero, Hero_2D).score >= 1);

    key_event(*game.input, .SPACE, true);
    play(game, 6);
    check("the hero jumped", body_position_2d(game, hero).y > start.y + 0.3);
}

typeset :: () {
    game := open("type");

    defer destroy_game(game);

    play(game, 2);

    texts := count_of(game, Text);

    check(tprint("four boards with captions, a paragraph and the help are text (%)", texts), texts == 10);

    // The last scene's key reaches it from another scene.
    key_event(*game.input, ._1, true);
    play(game, 2);
    check("key 1 leaves the type scene for the gallery", alive(*game.world, find_named(game, "Gold 2")));

    key_event(*game.input, ._1, false);
    key_event(*game.input, ._7, true);
    play(game, 2);
    check("key 7 comes back to the type scene", alive(*game.world, find_named(game, "Thai board")));
}

// The server plays the scene; a client joins over a loopback network that loses and delays packets.
network_lab :: () {
    server := open("netlab");

    defer destroy_game(server);

    network := loopback_network(3);
    network.default_conditions = .{ latency = 0.05, jitter = 0.01, loss = 0.03 };

    listener := loopback_listen(network, "server");
    host := net_host(server, .{ transport = *listener, seed = 1 });

    client := create_game(.{ window = false, threads = 0 });
    link := loopback_client(network, "client");
    joined := net_join(client, "server", .{ transport = *link, seed = 2 });

    for 1..600 {
        loopback_advance(network, DT);
        tick(server, DT);
        tick(client, DT);
    }

    remote: s64;
    for joined.remote if it.id != 0 remote += 1;

    check("the client connected", joined.state == .CONNECTED);
    check("the client holds the bot and four pickups", remote == 5);

    // The counters on the server's pickups arrive on the client.
    taken_server: s64;
    taken_client: s64;

    for view: query(*server.world, .[Pickup_State]) for column(view, Pickup_State) taken_server += it.taken;
    for view: query(*client.world, .[Pickup_State]) for column(view, Pickup_State) taken_client += it.taken;

    check("the bot picked something up", taken_server >= 1);
    check("the client saw the pickups taken", taken_client >= 1 && taken_client <= taken_server);

    net_close(joined);
    net_close(host);
    destroy_game(client);
    close(*link);
    close(*listener);
    free_loopback(network);
}

main :: () {
    gallery();
    land();
    playground();
    town();
    platformer();
    network_lab();
    typeset();

    if failures {
        print("showcase: % of % checks failed\n", failures, checks);
        exit(1);
    }

    print("showcase: % scenes, % checks passed\n", 7, checks);
}
