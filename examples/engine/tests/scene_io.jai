#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import "String";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

Scene_Fs :: #import "Extensions/File";
Scene_Raw :: #import "File";

// --- Components of the tests: nested structs, enums, flags, arrays, references ---

Mood :: enum u8 {
    CALM;
    ANGRY;
    SLEEPY;
}

Perk :: enum_flags u16 {
    FAST;
    STRONG;
    LUCKY;
}

Stats :: struct {
    health: float = 100;
    armor: s16 = 5;
    mood: Mood = .SLEEPY;
    perks: Perk;
    tags: [3] u8;
}

Hero :: struct {
    name: string;
    stats: Stats;
    level: u64 = 1;
    score: s64;
    precise: float64 = 0.1;
    home: Vec3 = .{ 1, 2, 3 };
    friend: Entity;
    weapon: Mesh_Handle;
    skin: Texture_Handle;
    history: [..] s32;
    secret: s32 = 7; @hidden
    cache: s32 = 9; @transient
}

Marker :: struct {}

Scratch :: struct @Transient {
    value: s32 = 3;
}

scene_register :: () {
    register_components(.[Hero, Marker, Scratch, Stats]);
}

scene_headless :: () -> *Game {
    scene_register();
    return create_game(.{ window = false, threads = 0 });
}

// A game with the assets the scenes name.
scene_game :: () -> *Game {
    game := scene_headless();
    mesh := make_box(Vec3.{ 1, 1, 1 });

    add_mesh(*game.assets, mesh, "crate");
    add_mesh(*game.assets, make_sphere(), "ball");
    add_texture(*game.assets, make_checker(8, 2), "checker");
    add_material(*game.assets, .{ base_color = .{ 0.2, 0.4, 0.6, 1 }, metallic = 0.3 }, "blue");
    add_clip(*game.assets, .{ channels = 1, sample_rate = 8000 }, "beep");

    return game;
}

// Every built-in component, on a little hierarchy, plus entities the scene must not contain.
scene_build :: (game: *Game) -> Entity {
    world := *game.world;
    assets := *game.assets;
    crate := find(*assets.meshes, "crate");
    blue := find(*assets.materials, "blue");

    root := spawn_with(world, Name.{ intern("root") }, Transform.{ position = Vec3.{ 1, 2, 3 }, rotation = quat_axis_angle(Vec3.{ 0, 1, 0 }, 0.5), scale = Vec3.{ 2, 2, 2 } },
                       Spin.{ axis = Vec3.{ 0, 0, 1 }, speed = 0.25 });
    camera := spawn_with(world, Name.{ intern("camera") }, Transform.{}, Camera.{ projection = .ORTHOGRAPHIC, fov = 45, priority = -2, clear_color = .{ 1, 0, 0, 1 } },
                         Audio_Listener.{ gain = 1.5 });
    sun := spawn_with(world, Name.{ intern("sun") }, Transform.{}, Light.{ kind = .SPOT, intensity = 9.5, range = 33, cast_shadows = false });
    body := spawn_with(world, Name.{ intern("body") }, Transform.{ position = Vec3.{ 0, 1, 0 } },
                       Mesh_Renderer.{ mesh = crate, material = blue, visible = false },
                       Rigid_Body.{ kind = .KINEMATIC, mass = 3, layer = 4, mask = 0xF0F0, continuous = true, handle = 99 },
                       Collider.{ shape = .CAPSULE, radius = 0.25, height = 2, mesh = crate, offset = Vec3.{ 0, 0.5, 0 } });
    label := spawn_with(world, Name.{ intern("label") }, Sprite.{ texture = find(*assets.textures, "checker"), region = .{ 0, 0, 0.5, 0.5 }, layer = 3, flip_x = true },
                        Text.{ text = intern("hello \"world\"\n"), size = 24 }, Audio_Source.{ clip = find(*assets.clips, "beep"), looping = true, volume = 0.5 });

    set_parent(world, camera, root);
    set_parent(world, sun, root);
    set_parent(world, body, camera);

    // Never saved: an editor-only entity, and the world matrices (transient).
    spawn_with(world, Name.{ intern("gizmo") }, Editor_Only.{});
    tick(game, 1.0 / 60);

    return label;
}

scene_round_trips_every_builtin_component :: (t: *Test) {
    source := scene_game();

    defer destroy_game(source);
    scene_build(source);
    assert(has(*source.world, find_entity(*source.world, "root"), World_Matrix));

    text := scene_to_string(*source.world, *source.assets);

    defer Basic.free(text.data);
    assert(!contains(text, "gizmo") && !contains(text, "World_Matrix") && !contains(text, "Editor_Only"));
    assert(contains(text, "\"crate\"") && contains(text, "\"blue\"") && contains(text, "\"checker\"") && contains(text, "\"beep\""));
    assert(!contains(text, "\"handle\""));

    target := scene_game();

    defer destroy_game(target);
    // Spawn something first so the entity indices differ from the source's.
    for 1..5 spawn(*target.world);

    result := load_scene(target, text);

    assert(result.ok && result.warnings == 0 && result.entities.count == 5);

    a := *source.world;
    b := *target.world;
    root := find_entity(b, "root");
    camera := find_entity(b, "camera");
    body := find_entity(b, "body");
    label := find_entity(b, "label");

    assert(is_valid(root) && is_valid(camera) && is_valid(body) && is_valid(label));
    assert(find_entity(b, "gizmo") == NO_ENTITY);

    // Hierarchy.
    assert(parent_of(b, camera) == root && parent_of(b, body) == camera && parent_of(b, root) == NO_ENTITY);
    assert(children_of(b, root).count == 2);

    // Values.
    transform := get(b, root, Transform);
    original := get(a, find_entity(a, "root"), Transform);

    assert(transform.position == original.position && transform.scale == original.scale);
    assert(transform.rotation.x == original.rotation.x && transform.rotation.y == original.rotation.y && transform.rotation.w == original.rotation.w);
    spin := get(b, root, Spin);

    assert(spin.axis == Vec3.{ 0, 0, 1 } && spin.speed == 0.25);
    cam := get(b, camera, Camera);

    assert(cam.projection == .ORTHOGRAPHIC && cam.fov == 45 && cam.priority == -2 && cam.clear_color.r == 1 && cam.near == 0.1);
    assert(get(b, camera, Audio_Listener).gain == 1.5);
    light := get(b, find_entity(b, "sun"), Light);

    assert(light.kind == .SPOT && light.intensity == 9.5 && light.range == 33 && !light.cast_shadows);
    renderer := get(b, body, Mesh_Renderer);

    assert(renderer.mesh == find(*target.assets.meshes, "crate") && renderer.material == find(*target.assets.materials, "blue") && !renderer.visible);
    assert(is_valid(renderer.mesh) && is_valid(renderer.material));
    rigid := get(b, body, Rigid_Body);

    assert(rigid.kind == .KINEMATIC && rigid.mass == 3 && rigid.layer == 4 && rigid.mask == 0xF0F0 && rigid.continuous);
    assert(rigid.handle == 0); // @hidden: not saved
    collider := get(b, body, Collider);

    assert(collider.shape == .CAPSULE && collider.height == 2 && collider.mesh == renderer.mesh && collider.offset == Vec3.{ 0, 0.5, 0 });
    sprite := get(b, label, Sprite);

    assert(sprite.texture == find(*target.assets.textures, "checker") && sprite.region.z == 0.5 && sprite.layer == 3 && sprite.flip_x && !sprite.flip_y);
    assert(get(b, label, Text).text == "hello \"world\"\n" && get(b, label, Text).size == 24);
    audio := get(b, label, Audio_Source);

    assert(audio.clip == find(*target.assets.clips, "beep") && audio.looping && audio.volume == 0.5 && audio.voice == -1);

    // Saving what was loaded gives the same scene (ids are by creation order, and the 5 spawned
    // blanks have no components, so compare by saving a fresh target).
    fresh := scene_game();

    defer destroy_game(fresh);
    assert(load_scene(fresh, text).ok);
    again := scene_to_string(*fresh.world, *fresh.assets);

    defer Basic.free(again.data);
    assert(again == text);
} @test

scene_output_is_stable :: (t: *Test) {
    game := scene_game();

    defer destroy_game(game);
    scene_build(game);
    first := scene_to_string(*game.world, *game.assets);

    defer Basic.free(first.data);
    second := scene_to_string(*game.world, *game.assets);

    defer Basic.free(second.data);
    assert(first == second && first.count > 500);

    builder: String_Builder;

    save_scene(*game.world, *game.assets, *builder);
    third := builder_to_string(*builder);

    defer Basic.free(third.data);
    assert(third == first);

    // Floats print as the shortest text that reads back exactly.
    assert(contains(first, "0.1") && !contains(first, "0.100000"));
} @test

scene_custom_components_round_trip :: (t: *Test) {
    source := scene_game();

    defer destroy_game(source);
    w := *source.world;

    friend := spawn_with(w, Name.{ intern("friend") });
    hero := spawn(w);
    stats := Stats.{ health = 42.5, armor = -3, mood = .ANGRY, perks = .FAST | .LUCKY, tags = .[1, 2, 255] };
    value := Hero.{ name = intern("Ada"), stats = stats, level = 18446744073709551615, score = -9000000000, precise = 0.3, home = Vec3.{ -1, 0.5, 8 },
                    friend = friend, weapon = find(*source.assets.meshes, "ball"), skin = find(*source.assets.textures, "checker"), secret = 1, cache = 2 };

    array_add(*value.history, 5, -6, 7);
    add(w, hero, value);
    array_free(value.history);
    add(w, hero, Marker.{});
    add(w, hero, Scratch.{ value = 99 });
    add(w, hero, Name.{ intern("hero") });

    text := scene_to_string(w, *source.assets);

    defer Basic.free(text.data);
    assert(contains(text, "\"ANGRY\"") && contains(text, "\"FAST\"") && contains(text, "\"LUCKY\"") && contains(text, "\"Marker\""));
    assert(!contains(text, "Scratch") && !contains(text, "secret") && !contains(text, "cache"));
    assert(contains(text, "18446744073709551615"));

    target := scene_game();

    defer destroy_game(target);
    for 1..3 spawn(*target.world);

    assert(load_scene(target, text).ok);

    b := *target.world;
    loaded := find_entity(b, "hero");
    got := get(b, loaded, Hero);

    assert(got != null && got.name == "Ada" && got.level == 18446744073709551615 && got.score == -9000000000);
    assert(got.precise == 0.3 && got.home == Vec3.{ -1, 0.5, 8 });
    assert(got.stats.health == 42.5 && got.stats.armor == -3 && got.stats.mood == .ANGRY && got.stats.perks == (Perk.FAST | .LUCKY));
    assert(got.stats.tags[0] == 1 && got.stats.tags[1] == 2 && got.stats.tags[2] == 255);
    assert(got.friend == find_entity(b, "friend") && is_valid(got.friend) && got.friend != friend);
    assert(got.weapon == find(*target.assets.meshes, "ball") && got.skin == find(*target.assets.textures, "checker"));
    assert(got.history.count == 3 && got.history[0] == 5 && got.history[1] == -6 && got.history[2] == 7);
    assert(got.secret == 7 && got.cache == 9); // not saved: defaults
    assert(has(b, loaded, Marker) && !has(b, loaded, Scratch));
} @test

// A component reference to a component of another entity.
Follower :: struct {
    leader: Component_Handle(Light);
}

scene_component_handles_round_trip_and_follow_their_entity :: (t: *Test) {
    source := scene_game();

    defer destroy_game(source);
    w := *source.world;

    leader := spawn_with(w, Name.{ intern("leader") }, Light.{});

    spawn_with(w, Name.{ intern("follower") }, Follower.{ leader = .{ leader } });
    text := scene_to_string(w, *source.assets);

    defer Basic.free(text.data);

    target := scene_game();

    defer destroy_game(target);
    for 1..3 spawn(*target.world);

    assert(load_scene(target, text).ok);

    b := *target.world;
    got := get(b, find_entity(b, "follower"), Follower);

    assert(got != null && got.leader.entity == find_entity(b, "leader") && got.leader.entity != leader);
    assert(resolve(b, got.leader) == get(b, find_entity(b, "leader"), Light));
} @test

scene_loads_with_different_registration_order :: (t: *Test) {
    source := scene_game();

    defer destroy_game(source);
    scene_build(source);
    _ := spawn_with(*source.world, Hero.{ name = intern("h") }, Marker.{}, Name.{ intern("late") });
    text := scene_to_string(*source.world, *source.assets);

    defer Basic.free(text.data);

    // The target has tables in the opposite order of component use before the scene arrives.
    target := scene_game();

    defer destroy_game(target);
    w := *target.world;

    spawn_with(w, Marker.{}, Hero.{}, Spin.{});
    spawn_with(w, Spin.{}, Transform.{}, Name.{ intern("other") });
    spawn_with(w, Light.{}, Camera.{});
    result := load_scene(target, text);

    assert(result.ok && result.warnings == 0);

    late := find_entity(w, "late");

    assert(has(w, late, Hero) && has(w, late, Marker) && get(w, late, Hero).name == "h");
    root := find_entity(w, "root");

    assert(get(w, root, Transform).position == Vec3.{ 1, 2, 3 } && get(w, root, Spin).speed == 0.25);
    assert(parent_of(w, find_entity(w, "camera")) == root);

} @test

scene_colours_are_hex_and_old_floats_still_load :: (t: *Test) {
    game := scene_headless();

    defer destroy_game(game);
    lamp := spawn_with(*game.world, Name.{ intern("lamp") }, Transform.{}, Light.{ color = to_linear(hex("#ff8800")) });
    text := scene_to_string(*game.world, *game.assets);

    defer Basic.free(text.data);
    expect(contains(text, "\"#ff8800ff\""), text);

    other := scene_headless();

    defer destroy_game(other);
    loaded := load_scene(other, text);

    expect(loaded.ok && loaded.warnings == 0);
    expect(get(*other.world, loaded.entities[0], Light).color == get(*game.world, lamp, Light).color);

    // Scenes saved before colours were hex hold linear floats, three or four of them.
    old := #string END
{ "format": "jacket-scene", "version": 1, "entities": [
    { "id": 0, "components": { "Light": { "color": [1.0, 0.5, 0.25, 0.75] } } },
    { "id": 1, "components": { "Light": { "color": [0.2, 0.4, 0.6] } } },
    { "id": 2, "components": { "Light": { "color": "#00ff0080" } } },
    { "id": 3, "components": { "Light": { "color": "orange" } } }
  ] }
END;
    result := load_scene(other, old);

    expect(result.ok && result.entities.count == 4 && result.warnings == 1);
    expect(get(*other.world, result.entities[0], Light).color == Color.{ 1, 0.5, 0.25, 0.75 });
    expect(get(*other.world, result.entities[1], Light).color == Color.{ 0.2, 0.4, 0.6, 1 });
    expect(get(*other.world, result.entities[2], Light).color == to_linear(hex("#00ff0080")));
    plain: Light;

    expect(get(*other.world, result.entities[3], Light).color == plain.color, "a bad colour keeps the default");
} @test

scene_skips_unknown_and_keeps_defaults :: (t: *Test) {
    game := scene_headless();

    defer destroy_game(game);
    text := #string END
{ "format": "jacket-scene", "version": 1, "future": [1, 2],
  "entities": [
    { "id": 4, "components": {
        "Name": { "text": "old", "color": "red" },
        "Hologram": { "intensity": 3 },
        "Light": { "intensity": 7, "kind": "NO_SUCH_KIND", "range": "far" },
        "Camera": { "fov": 90 },
        "Parent": { "entity": 9 } } },
    { "id": 5, "components": { "Transform": { "position": [1, 2] }, "Camera": {} } }
  ] }
END;

    result := load_scene(game, text);

    assert(result.ok && result.entities.count == 2);
    // Unknown: Hologram, Name.color, Light kind and range (bad values), Parent -> entity 9, position.
    assert(result.warnings == 6);

    a := result.entities[0];
    b := result.entities[1];

    assert(get(*game.world, a, Name).text == "old");
    light := get(*game.world, a, Light);

    assert(light.intensity == 7 && light.kind == .DIRECTIONAL && light.range == 10);
    assert(get(*game.world, a, Camera).fov == 90 && get(*game.world, a, Camera).near == 0.1);
    assert(!has(*game.world, a, Parent));
    assert(get(*game.world, b, Transform).scale == Vec3.{ 1, 1, 1 });
    assert(get(*game.world, b, Camera).fov == 60);
} @test

scene_rejects_bad_documents :: (t: *Test) {
    game := scene_headless();

    defer destroy_game(game);
    assert(!load_scene(game, "{ nope").ok);
    assert(!load_scene(game, "[1]").ok);
    assert(!load_scene(game, "{\"format\":\"other\",\"entities\":[]}").ok);
    assert(!load_scene(game, "{\"format\":\"jacket-scene\",\"version\":99,\"entities\":[]}").ok);
    assert(!load_scene(game, "{\"format\":\"jacket-scene\"}").ok);
    assert(!load_scene(game, "{\"entities\":[{\"id\":-5}]}").ok);
    assert(entity_count(*game.world) == 0);
    assert(load_scene(game, "{\"entities\":[]}").ok);

    // A parent loop from a hand-edited file is broken instead of hanging the scene graph.
    looped := load_scene(game, #string END
{ "entities": [
  { "id": 0, "components": { "Parent": { "entity": 1 }, "Transform": {} } },
  { "id": 1, "components": { "Parent": { "entity": 0 }, "Transform": {} } } ] }
END);

    assert(looped.ok && looped.warnings >= 1);
    tick(game, 1.0 / 60);
    assert(entity_count(*game.world) == 2);
    assert(!(has(*game.world, looped.entities[0], Parent) && has(*game.world, looped.entities[1], Parent)));
} @test

scene_entity_copy_paste :: (t: *Test) {
    game := scene_game();

    defer destroy_game(game);
    w := *game.world;

    top := spawn_with(w, Name.{ intern("top") }, Transform.{});
    a := spawn_with(w, Name.{ intern("a") }, Transform.{ position = Vec3.{ 1, 0, 0 } }, Mesh_Renderer.{ mesh = find(*game.assets.meshes, "crate") });
    b := spawn_with(w, Name.{ intern("b") }, Transform.{});
    c := spawn_with(w, Name.{ intern("c") }, Hero.{ friend = b });

    set_parent(w, a, top);
    set_parent(w, b, a);
    set_parent(w, c, b);
    tick(game, 1.0 / 60);

    // Text copy and paste of a subtree under another parent.
    text := serialize_entity(w, *game.assets, a);

    defer Basic.free(text.data);
    assert(!contains(text, "\"top\""));
    other := spawn_with(w, Name.{ intern("other") }, Transform.{});
    pasted := deserialize_entity(game, text, other);

    assert(is_valid(pasted) && entity_count(w) == 4 + 1 + 3);
    assert(get(w, pasted, Name).text == "a" && parent_of(w, pasted) == other);
    assert(get(w, pasted, Mesh_Renderer).mesh == find(*game.assets.meshes, "crate"));
    pasted_b := children_of(w, pasted)[0];
    pasted_c := children_of(w, pasted_b)[0];

    assert(get(w, pasted_b, Name).text == "b" && get(w, pasted_c, Hero).friend == pasted_b);
    assert(!is_valid(deserialize_entity(game, "garbage")));

    // Direct duplicate of a subtree: references among copies are remapped, the original's stay.
    before := entity_count(w);
    duplicate := copy_entity(w, a);

    assert(entity_count(w) == before + 3 && duplicate != a);
    assert(parent_of(w, duplicate) == top);
    assert(!has(w, duplicate, World_Matrix));
    copy_b := children_of(w, duplicate)[0];
    copy_c := children_of(w, copy_b)[0];

    assert(get(w, copy_c, Hero).friend == copy_b && copy_b != b);
    assert(get(w, c, Hero).friend == b);
    assert(get(w, duplicate, Transform).position == Vec3.{ 1, 0, 0 });

    // The copy is independent.
    get(w, duplicate, Transform).position = Vec3.{ 5, 5, 5 };
    assert(get(w, a, Transform).position == Vec3.{ 1, 0, 0 });
    assert(!is_valid(copy_entity(w, NO_ENTITY)));
} @test

scene_files_round_trip :: (t: *Test) {
    path := scratch_path(tprint("jacket-engine-scene-test-%.scene.json", Scratch_System.process_id()));

    defer Scene_Fs.erase(path);

    source := scene_game();

    defer destroy_game(source);
    scene_build(source);
    assert(save_scene(*source.world, *source.assets, path));

    target := scene_game();

    defer destroy_game(target);
    result := load_scene_file(target, path);

    assert(result.ok && result.entities.count == 5);
    assert(!load_scene_file(target, tprint("%.missing", path)).ok);
} @test

// A scene with hand-made values for the TOML tests.
build_scene_for_toml :: (game: *Game) {
    scene_build(game);
    hero := spawn_with(*game.world, Name.{ intern("hero") },
                       Hero.{ level = 18446744073709551615, stats = .{ mood = .ANGRY, perks = .FAST | .LUCKY }, precise = 0.3 });
    array_add(*get(*game.world, hero, Hero).history, 4, 5);
}

scene_toml_round_trips :: (t: *Test) {
    source := scene_game();

    defer destroy_game(source);
    build_scene_for_toml(source);

    toml := save_scene_toml(*source.world, *source.assets);

    defer Basic.free(toml.data);
    assert(contains(toml, "[[entities]]") && contains(toml, "[entities.components.Transform]") && contains(toml, "18446744073709551615"));
    assert(!contains(toml, "World_Matrix"));

    target := scene_game();

    defer destroy_game(target);
    for 1..4 spawn(*target.world);

    result := load_scene_toml(target, toml);

    assert(result.ok && result.warnings == 0 && result.entities.count == 6);

    // The same scene as JSON: saving what was loaded gives the same document either way.
    fresh := scene_game();

    defer destroy_game(fresh);
    assert(load_scene_toml(fresh, toml).ok);
    from_toml := scene_to_string(*fresh.world, *fresh.assets);

    defer Basic.free(from_toml.data);
    from_source := scene_to_string(*source.world, *source.assets);

    defer Basic.free(from_source.data);
    assert(from_toml == from_source);

    again := save_scene_toml(*fresh.world, *fresh.assets);

    defer Basic.free(again.data);
    assert(again == toml);

    hero := get(*fresh.world, find_entity(*fresh.world, "hero"), Hero);

    assert(hero.level == 18446744073709551615 && hero.stats.mood == .ANGRY && hero.stats.perks == (Perk.FAST | .LUCKY));
    assert(!load_scene_toml(fresh, "this is = = not toml").ok);
} @test

scene_toml_is_hand_editable :: (t: *Test) {
    game := scene_headless();

    defer destroy_game(game);
    text := #string END
format = "jacket-scene"
version = 1

[[entities]]
id = 0
[entities.components.Name]
text = "box"
[entities.components.Transform]
position = [1.5, 2, -3]
scale = [2, 2, 2]
[entities.components.Light]
kind = "POINT"
intensity = 4.25

[[entities]]
id = 1
[entities.components.Parent]
entity = 0
END;
    result := load_scene_toml(game, text);

    assert(result.ok && result.warnings == 0 && result.entities.count == 2);
    box := result.entities[0];

    assert(get(*game.world, box, Name).text == "box");
    assert(get(*game.world, box, Transform).position == Vec3.{ 1.5, 2, -3 });
    assert(get(*game.world, box, Light).kind == .POINT && get(*game.world, box, Light).intensity == 4.25);
    assert(parent_of(*game.world, result.entities[1]) == box);
} @test

builtin_components_include_the_physics_character_2d_bodies_and_animation :: (t: *Test) {
    register_builtin_components();

    for name: string.["Character_Controller", "Rigid_Body_2D", "Collider_2D", "Property_Animator"] {
        expect(find_component(name) != null, tprint("% is not registered for scenes", name));
    }
} @test

Route_Leg :: struct {
    samples: [..] s32;
}

Route :: struct {
    stops: [..] Entity;
    legs: [..] Route_Leg;
    gates: [2] Route_Leg;
}

scene_copy_gives_resizable_arrays_their_own_storage :: (t: *Test) {
    world: World;

    defer free(*world);

    root := spawn(*world);
    child := spawn(*world);

    set_parent(*world, child, root);

    route: Route;

    array_add(*route.stops, child);
    leg: Route_Leg;

    array_add(*leg.samples, 1);
    array_add(*route.legs, leg);
    array_add(*route.gates[1].samples, 2);
    add(*world, root, route);
    free_route(*route);

    copy := copy_entity(*world, root);
    original := get(*world, root, Route);
    copied := get(*world, copy, Route);

    // References among the copied entities follow the copy, and leave the original alone.
    expect_equal(original.stops[0], child);
    expect(copied.stops[0] != child);
    expect_equal(parent_of(*world, copied.stops[0]), copy);

    expect(copied.legs.data != original.legs.data);
    copied.legs[0].samples[0] = 10;
    copied.gates[1].samples[0] = 20;
    array_add(*copied.legs, .{});

    expect_equal(original.legs.count, 1);
    expect_equal(original.legs[0].samples[0], 1);
    expect_equal(original.gates[1].samples[0], 2);
} @test

free_route :: (route: *Route) {
    for route.legs array_free(it.samples);
    for route.gates array_free(it.samples);
    array_free(route.legs);
    array_free(route.stops);
}

// Adding the copy's components can grow the table the original's are in.
scene_copy_of_an_entity_in_a_full_table_keeps_its_values :: (t: *Test) {
    world: World;

    defer free(*world);

    // A table starts with room for 16 entities.
    originals: [16] Entity;
    for *originals it.* = spawn_with(*world, Spin.{ speed = cast(float) it_index }, Stats.{ health = 50, armor = 7 });

    copy := copy_entity(*world, originals[15]);

    expect(get(*world, copy, Spin).speed == 15);
    expect(get(*world, copy, Stats).armor == 7);
    expect(get(*world, copy, Stats).health == 50);
} @test

Turret_Aim :: struct {
    lead: float;
    on_fire: ();
}

Turret :: struct {
    ammo: s32;
    target_cache: *s32;
    aim: Turret_Aim;
    watchers: [..] *s32;
    scratch: *u8; @transient
}

scene_warns_once_for_each_member_it_cannot_write :: (t: *Test) {
    world: World;

    defer free(*world);
    assets: Assets;

    defer free(*assets);

    for 1..3 spawn_with(*world, Turret.{ ammo = 8 });

    for 1..2 {
        text := scene_to_string(*world, *assets);
        expect(contains(text, "\"ammo\"") && !contains(text, "target_cache"));
        Basic.free(text.data);
    }

    warnings: [..] string;
    warnings.allocator = temp;
    for log_entries if it.level == .WARNING && contains(it.text, "'Turret'") array_add(*warnings, it.text);

    expect(warnings.count == 3, tprint("%", warnings));

    for member: string.["target_cache", "aim.on_fire", "watchers"] {
        named := 0;
        for warnings if contains(it, tprint("'%'", member)) named += 1;
        expect(named == 1, tprint("% is named % times in %", member, named, warnings));
    }
} @test

// A second name for a file shows how it was saved over: a file written in place changes under both names, a
// replaced one keeps the old content under the other name, so there is always one whole file.
saving_replaces_the_old_file :: (t: *Test) {
    folder, failure := Scene_Fs.make_temp_dir("jacket-engine-save-");

    assert(!Scene_Fs.failed(failure));
    defer Scene_Fs.remove_temp_dir(*folder);

    game := create_game(.{ window = false, threads = 0, asset_root = folder.path });

    defer destroy_game(game);
    e := spawn_with(*game.world, Name.{ intern("before") });

    for name: string.["level.scene", "thing.prefab"] {
        path := Scene_Fs.join(folder.path, name);
        old := Scene_Fs.join(folder.path, tprint("%.old", name));

        set_name(game, e, "before");
        expect(scene_save_as(game, e, name, path));
        assert(Scene_Raw.file_link(old, path));

        set_name(game, e, "after");
        expect(scene_save_as(game, e, name, path));

        expect(contains(Scene_Fs.read_text(path,, temp), "after"));
        expect(contains(Scene_Fs.read_text(old,, temp), "before"), tprint("% was written over in place", name));
        assert(!Scene_Fs.failed(Scene_Fs.erase(old)));
    }

    // Nothing else is left behind, and a file that cannot be written is reported.
    entries, _, _ := Scene_Fs.list(folder.path,, temp);

    expect_equal(entries.count, 2);
    expect(!save_scene(*game.world, *game.assets, Scene_Fs.join(folder.path, "missing", "level.scene")));
    expect(!is_valid(save_prefab(game, e, "missing/thing.prefab")));
} @test

// Saves the world as a scene, or `e` as a prefab, by the name of the file.
scene_save_as :: (game: *Game, e: Entity, name: string, path: string) -> bool {
    if ends_with(name, ".prefab") return is_valid(save_prefab(game, e, name));
    return save_scene(*game.world, *game.assets, path);
}

scene_vectors_that_are_not_finite_still_load :: (t: *Test) {
    zero := 0.0;
    nan := zero / zero;
    infinity := 1 / zero;

    game := scene_headless();

    defer destroy_game(game);
    spawn_with(*game.world, Transform.{ position = Vec3.{ nan, infinity, 3 }, scale = Vec3.{ 2, -infinity, 2 } });

    json := scene_to_string(*game.world, *game.assets);
    toml := save_scene_toml(*game.world, *game.assets);

    defer {
        Basic.free(json.data);
        Basic.free(toml.data);
    }

    for text, form: string.[json, toml] {
        other := scene_headless();

        defer destroy_game(other);
        loaded := ifx form == 1 then load_scene_toml(other, text) else load_scene(other, text);

        assert(loaded.ok);
        expect_equal(loaded.warnings, 0);

        // As for a lone number: what is not finite becomes 0, and the rest of the vector is kept.
        place := get(*other.world, loaded.entities[0], Transform);

        expect(place.position == Vec3.{ 0, 0, 3 }, tprint("position %", place.position));
        expect(place.scale == Vec3.{ 2, 0, 2 }, tprint("scale %", place.scale));
    }
} @test
