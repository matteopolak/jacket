// Prefabs: saving a tree of entities, instantiating it, per-instance overrides, apply and revert,
// nested prefabs, and following the prefab file when it changes.

#import "Basic";
Prefab_Basic :: #import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import "String";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

Prefab_Fs :: #import "Extensions/File";

prefab_game :: (root := ".") -> *Game {
    return create_game(.{ window = false, threads = 0, asset_root = root });
}

prefab_named :: (game: *Game, name: string, position: Vec3, parent := NO_ENTITY) -> Entity {
    e := spawn_with(*game.world, Transform.{ position = position }, Name.{ intern(name) });
    if is_valid(parent) set_parent(*game.world, e, parent);
    return e;
}

// A lamp: a root with a light, a post and a bulb below it.
prefab_lamp :: (game: *Game) -> Entity {
    lamp := prefab_named(game, "lamp", .{});

    add(*game.world, lamp, Light.{ kind = .POINT, intensity = 2, range = 8 });
    post := prefab_named(game, "post", .{ 0, 1, 0 }, lamp);

    prefab_named(game, "bulb", .{ 0, 0.5, 0 }, post);

    return lamp;
}

prefab_child :: (game: *Game, root: Entity, name: string) -> Entity {
    list: [..] Entity;
    list.allocator = temp;
    array_add(*list, root);

    i := 0;
    while i < list.count {
        e := list[i];
        names := get(*game.world, e, Name);

        if names && names.text == name return e;
        for child: children_of(*game.world, e) array_add(*list, child);

        i += 1;
    }

    return NO_ENTITY;
}

prefab_intensity :: (game: *Game, e: Entity) -> float {
    return get(*game.world, e, Light).intensity;
}

prefab_count_named :: (game: *Game, name: string) -> s64 {
    total: s64;

    for view: query(*game.world, .[Name]) {
        for column(view, Name) if it.text == name total += 1;
    }

    return total;
}

prefab_saves_and_instantiates :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    lamp := prefab_lamp(game);

    prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);

    assert(is_valid(prefab));
    assert(find_prefab(game, "lamp.prefab") == prefab);
    text := get(*game.assets.prefabs, prefab).text;

    assert(contains(text, "\"root\"") && contains(text, "\"bulb\""));
    assert(!contains(text, "Prefab_Instance"), "an entity's own membership is not part of the file");

    // The saved entities are an instance now.
    member := get(*game.world, lamp, Prefab_Instance);

    assert(member.prefab == "lamp.prefab" && member.root == lamp && member.source_id >= 1);

    copy := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 5, 0, 0 } });

    assert(is_valid(copy) && copy != lamp);
    assert(entity_count(*game.world) == 6);
    assert(prefab_intensity(game, copy) == 2);
    assert(get(*game.world, copy, Transform).position == Vec3.{ 5, 0, 0 });

    post := prefab_child(game, copy, "post");
    bulb := prefab_child(game, copy, "bulb");

    assert(is_valid(post) && is_valid(bulb));
    assert(parent_of(*game.world, post) == copy && parent_of(*game.world, bulb) == post);
    tick(game, 1.0 / 60);
    assert(approx_equal(world_position(*game.world, bulb), Vec3.{ 5, 1.5, 0 }, 0.0001));

    // Every entity of the copy knows its prefab, its root and which of the prefab's entities it is.
    ids: [3] s32;

    for e, i: Entity.[copy, post, bulb] {
        instance := get(*game.world, e, Prefab_Instance);
        assert(instance.prefab == "lamp.prefab" && instance.root == copy);
        ids[i] = instance.source_id;
    }

    assert(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
    assert(ids[1] == get(*game.world, prefab_child(game, lamp, "post"), Prefab_Instance).source_id, "the same entity has the same id in every instance");
} @test

many_instances_and_parents :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    lamp := prefab_lamp(game);
    prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);
    street := prefab_named(game, "street", .{ 0, 0, 10 });

    roots: [..] Entity;
    roots.allocator = temp;
    for 0..19 array_add(*roots, instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ cast(float) it * 3, 0, 0 } }, street));

    assert(entity_count(*game.world) == 3 + 1 + 20 * 3);
    assert(children_of(*game.world, street).count == 20);
    tick(game, 1.0 / 60);

    for root, i: roots {
        assert(prefab_root(*game.world, root) == root);
        assert(prefab_root(*game.world, prefab_child(game, root, "bulb")) == root);
        assert(approx_equal(world_position(*game.world, root), Vec3.{ cast(float) i * 3, 0, 10 }, 0.0001));
    }

    assert(prefab_root(*game.world, street) == NO_ENTITY);
    assert(!is_valid(instantiate_prefab(game, .{})), "no such prefab");
} @test

editing_the_prefab_updates_instances_except_overrides :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    lamp := prefab_lamp(game);
    prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);

    a := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 1, 0, 0 } });
    b := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 2, 0, 0 } });
    c := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 3, 0, 0 } });

    assert(record_overrides(game, a) == 0);

    // `a` changes its light's intensity and its post's name; `b` only moves its bulb.
    get(*game.world, a, Light).intensity = 9;
    set_name(game, prefab_child(game, a, "post"), "tall post");
    get(*game.world, prefab_child(game, b, "bulb"), Transform).position = Vec3.{ 0, 2, 0 };
    assert(record_overrides(game, a) == 2, "got %", record_overrides(game, a));
    assert(record_overrides(game, b) == 1);
    assert(record_overrides(game, c) == 0);
    assert(override_count(*game.world, a) == 2);

    // The prefab changes: a new intensity, a new colour, and the post gets a new name too.
    get(*game.world, lamp, Light).intensity = 4;
    get(*game.world, lamp, Light).color = .{ 1, 0, 0, 1 };
    set_name(game, prefab_child(game, lamp, "post"), "pole");
    apply := apply_to_prefab(game, lamp);

    assert(apply);

    // Overridden fields stay, everything else follows.
    assert(prefab_intensity(game, a) == 9, "a overrides its intensity");
    assert(get(*game.world, a, Light).color == Color.{ 1, 0, 0, 1 }, "but follows the colour");
    assert(get(*game.world, prefab_child(game, a, "tall post"), Name).text == "tall post");
    assert(prefab_intensity(game, b) == 4 && prefab_intensity(game, c) == 4);
    assert(get(*game.world, prefab_child(game, b, "pole"), Name).text == "pole");
    assert(get(*game.world, prefab_child(game, b, "bulb"), Transform).position == Vec3.{ 0, 2, 0 }, "b keeps its bulb");
    assert(get(*game.world, prefab_child(game, c, "bulb"), Transform).position == Vec3.{ 0, 0.5, 0 });

    // Placement is the instance's own.
    assert(get(*game.world, a, Transform).position == Vec3.{ 1, 0, 0 });
    assert(record_overrides(game, a) == 2 && record_overrides(game, b) == 1 && record_overrides(game, c) == 0);
} @test

revert_puts_an_instance_back :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    lamp := prefab_lamp(game);
    prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);
    a := instantiate_prefab(game, prefab);

    get(*game.world, a, Light).intensity = 9;
    get(*game.world, a, Light).range = 1;
    despawn(*game.world, prefab_child(game, a, "bulb"));
    remove_component(*game.world, prefab_child(game, a, "post"), Name);
    add(*game.world, a, Spin.{ speed = 3 });
    assert(record_overrides(game, a) == 5, "got %", record_overrides(game, a));

    // Recorded overrides survive a sync.
    sync_prefab_instances(game, prefab);
    assert(prefab_intensity(game, a) == 9 && !is_valid(prefab_child(game, a, "bulb")) && has(*game.world, a, Spin));

    assert(revert_instance(game, a));
    assert(prefab_intensity(game, a) == 2 && get(*game.world, a, Light).range == 8);
    assert(is_valid(prefab_child(game, a, "bulb")), "the deleted entity is back");
    assert(has(*game.world, prefab_child(game, a, "post"), Name), "so is the removed component");
    assert(override_count(*game.world, a) == 0);
    assert(record_overrides(game, a) == 0);
} @test

apply_makes_the_instance_the_prefab :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    lamp := prefab_lamp(game);
    prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);
    a := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 1, 0, 0 } });
    b := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 2, 0, 0 } });
    before := version(*game.assets.prefabs, prefab);

    // `a` grows a new part and a new light intensity, loses its bulb, and applies that.
    get(*game.world, a, Light).intensity = 7;
    prefab_named(game, "shade", .{ 0, 1.5, 0 }, prefab_child(game, a, "post"));
    despawn(*game.world, prefab_child(game, a, "bulb"));
    assert(record_overrides(game, a) > 0);
    assert(apply_to_prefab(game, a));

    assert(version(*game.assets.prefabs, prefab) > before);
    assert(override_count(*game.world, a) == 0, "applying clears the overrides");
    assert(prefab_intensity(game, b) == 7);
    assert(is_valid(prefab_child(game, b, "shade")) && !is_valid(prefab_child(game, b, "bulb")));
    assert(parent_of(*game.world, prefab_child(game, b, "shade")) == prefab_child(game, b, "post"));
    assert(get(*game.world, b, Transform).position == Vec3.{ 2, 0, 0 }, "placement stays");

    // New instances come with the new shape.
    c := instantiate_prefab(game, prefab);

    assert(prefab_intensity(game, c) == 7 && is_valid(prefab_child(game, c, "shade")));
    assert(prefab_count_named(game, "shade") == 4 && prefab_count_named(game, "bulb") == 0, "the lamp follows too");
} @test

things_the_instance_adds_are_left_alone :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    lamp := prefab_lamp(game);
    prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);
    a := instantiate_prefab(game, prefab);

    // A child of the instance that is not in the prefab, and the prefab losing its bulb.
    moth := prefab_named(game, "moth", .{}, prefab_child(game, a, "bulb"));

    despawn(*game.world, prefab_child(game, lamp, "bulb"));
    assert(apply_to_prefab(game, lamp));

    assert(!is_valid(prefab_child(game, a, "bulb")), "the prefab's entity is gone");
    assert(alive(*game.world, moth), "the moth is not the prefab's to remove");
    assert(parent_of(*game.world, moth) == a, "it moved up to the instance");
} @test

prefab_files_hot_reload :: (t: *Test) {
    folder := scratch_path(tprint("jacket-engine-prefab-%", Scratch_System.process_id()));

    Prefab_Fs.remove_tree(folder);
    failure := Prefab_Fs.make_dir(folder, parents = true);

    assert(!Prefab_Fs.failed(failure));
    defer Prefab_Fs.remove_tree(folder);

    author := prefab_game(folder);

    defer destroy_game(author);
    lamp := prefab_lamp(author);
    saved := save_prefab(author, lamp, "lamp.prefab");

    assert(is_valid(saved));
    file := tprint("%/lamp.prefab", folder);

    Prefab_Fs.set_modified(file, 1_000_000_000 * 1_000_000_000);

    // Another game uses the file.
    game := prefab_game(folder);

    defer destroy_game(game);
    prefab := load_prefab(game, "lamp.prefab");

    assert(is_valid(prefab) && game.assets.prefabs.sources[prefab.index].path == "lamp.prefab");
    a := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 1, 0, 0 } });
    b := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 2, 0, 0 } });

    get(*game.world, a, Light).intensity = 9;
    assert(record_overrides(game, a) == 1);

    // Nothing changed: nothing reloads.
    assert(poll_hot_reload(game) == 0);
    assert(sync_prefab_instances(game, prefab) == 0, "everything is in sync");

    // Edit the file (the author saves the lamp again with other values).
    get(*author.world, lamp, Light).intensity = 5;
    set_name(author, lamp, "street lamp");
    assert(is_valid(save_prefab(author, lamp, "lamp.prefab")));
    Prefab_Fs.set_modified(file, 1_000_000_001 * 1_000_000_000);

    assert(poll_hot_reload(game) == 1);
    assert(game.assets.reloads == 1);
    tick(game, 1.0 / 60); // the prefabs system catches the instances up

    assert(prefab_intensity(game, a) == 9 && prefab_intensity(game, b) == 5);
    assert(get(*game.world, a, Name).text == "street lamp" && get(*game.world, b, Name).text == "street lamp");
    assert(get(*game.world, a, Transform).position == Vec3.{ 1, 0, 0 });
    assert(sync_prefab_instances(game, prefab) == 0, "one sync is enough");
    assert(poll_hot_reload(game) == 0);
} @test

instances_catch_up_when_a_scene_loads :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    lamp := prefab_lamp(game);
    prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);
    a := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 1, 0, 0 } });
    _ := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 2, 0, 0 } });

    get(*game.world, a, Light).intensity = 9;
    assert(record_overrides(game, a) == 1);

    text := scene_to_string(*game.world, *game.assets);

    defer Prefab_Basic.free(text.data);
    assert(contains(text, "Prefab_Instance") && contains(text, "lamp.prefab"));

    // The prefab file changed since the scene was saved.
    get(*game.world, lamp, Light).intensity = 4;
    assert(apply_to_prefab(game, lamp));
    prefab_text := get(*game.assets.prefabs, prefab).text;

    other := prefab_game();

    defer destroy_game(other);
    _ := add_prefab(other, "lamp.prefab", prefab_text);
    result := load_scene(other, text);

    assert(result.ok && result.warnings == 0, "warnings %", result.warnings);
    tick(other, 1.0 / 60);

    // The overriding instance kept its override, the others took the new value.
    values: [..] float;
    values.allocator = temp;

    for view: query(*other.world, .[Light]) {
        for column(view, Light) array_add(*values, it.intensity);
    }

    nines := 0;
    fours := 0;

    for values {
        if it == 9 nines += 1;
        if it == 4 fours += 1;
    }

    assert(values.count == 3 && nines == 1 && fours == 2, "intensities %", values);
} @test

nested_prefabs_stay_instances_of_their_own_prefab :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);

    crate := prefab_named(game, "crate", .{});

    add(*game.world, crate, Light.{ intensity = 1 });
    crate_prefab := save_prefab(game, crate, "crate.prefab", write_file = false);

    room := prefab_named(game, "room", .{});
    inside := instantiate_prefab(game, crate_prefab, Transform.{ position = Vec3.{ 1, 0, 1 } }, room);
    room_prefab := save_prefab(game, room, "room.prefab", write_file = false);

    copy := instantiate_prefab(game, room_prefab, Transform.{ position = Vec3.{ 10, 0, 0 } });
    nested := prefab_child(game, copy, "crate");

    assert(is_valid(nested) && nested != inside);
    member := get(*game.world, nested, Prefab_Instance);

    assert(member.prefab == "crate.prefab" && member.root == nested, "a nested instance is still the crate's");
    assert(prefab_root(*game.world, copy) == copy);
    assert(get(*game.world, copy, Prefab_Instance).prefab == "room.prefab");

    // Changing the crate prefab updates the crate inside every room.
    get(*game.world, crate, Light).intensity = 6;
    assert(apply_to_prefab(game, crate));
    assert(prefab_intensity(game, nested) == 6 && prefab_intensity(game, inside) == 6);
    assert(get(*game.world, nested, Transform).position == Vec3.{ 1, 0, 1 }, "where the crate stands in the room is the room's");
} @test

prefabs_sync_only_what_is_behind :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    lamp := prefab_lamp(game);
    prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);
    other_lamp := prefab_named(game, "other", .{});
    other := save_prefab(game, other_lamp, "other.prefab", write_file = false);

    for 1..10 instantiate_prefab(game, prefab);
    for 1..4 instantiate_prefab(game, other);

    assert(sync_prefab_instances(game, prefab) == 0 && sync_prefab_instances(game, other) == 0);

    get(*game.world, lamp, Light).intensity = 3;
    assert(apply_to_prefab(game, lamp), "applying syncs the others at once");
    assert(sync_prefab_instances(game, prefab) == 0);
    assert(sync_prefab_instances(game, other) == 0);

    // The system finds out by itself when a prefab asset changes under the instances.
    touch(*game.assets.prefabs, prefab);
    assert(sync_prefab_instances(game, prefab) == 11, "ten instances and the lamp itself, got %", sync_prefab_instances(game, prefab));
    touch(*game.assets.prefabs, prefab);
    tick(game, 1.0 / 60);
    assert(sync_prefab_instances(game, prefab) == 0);
} @test

// The instance of `name` in a loaded scene that stands at `x`.
prefab_loaded_at :: (game: *Game, loaded: Scene_Load, x: float) -> Entity {
    for loaded.entities {
        t := get(*game.world, it, Transform);
        if t && t.position.x == x && prefab_root(*game.world, it) == it return it;
    }

    return NO_ENTITY;
}

saving_a_scene_keeps_what_instances_changed :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    lamp := prefab_lamp(game);
    prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);
    a := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 1, 0, 0 } });

    // Nobody calls `record_overrides`: writing the scene does.
    get(*game.world, a, Light).intensity = 9;
    get(*game.world, prefab_child(game, a, "post"), Transform).position = Vec3.{ 0, 3, 0 };
    despawn(*game.world, prefab_child(game, a, "bulb"));
    add(*game.world, a, Spin.{ speed = 3 });
    remove_component(*game.world, lamp, Light);

    json := scene_to_string(*game.world, *game.assets);
    toml := save_scene_toml(*game.world, *game.assets);
    piece := serialize_entity(*game.world, *game.assets, a);

    defer {
        Prefab_Basic.free(json.data);
        Prefab_Basic.free(toml.data);
        Prefab_Basic.free(piece.data);
    }

    for text, form: string.[json, toml, piece] {
        other := prefab_game();

        defer destroy_game(other);
        add_prefab(other, "lamp.prefab", get(*game.assets.prefabs, prefab).text);
        loaded := ifx form == 1 then load_scene_toml(other, text) else load_scene(other, text);

        assert(loaded.ok);
        for 1..3 tick(other, 1.0 / 60);

        b := prefab_loaded_at(other, loaded, 1);

        assert(is_valid(b));
        expect(prefab_intensity(other, b) == 9, tprint("form %: the intensity is %", form, prefab_intensity(other, b)));
        expect(get(*other.world, prefab_child(other, b, "post"), Transform).position == Vec3.{ 0, 3, 0 }, "the moved post");
        expect(!is_valid(prefab_child(other, b, "bulb")), "the deleted bulb came back");
        expect(has(*other.world, b, Spin), "the added component is gone");
        if form != 2 expect(!has(*other.world, prefab_loaded_at(other, loaded, 0), Light), "the removed component came back");
    }
} @test

saving_a_scene_overrides_only_what_differs :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);

    // Written by hand: most fields are left to their defaults, and one component is from another program.
    prefab := add_prefab(game, "lamp.prefab", "{\"format\":\"jacket-scene\",\"root\":1,\"entities\":[{\"id\":1,\"components\":{\"Transform\":{},\"Light\":{\"intensity\":2.0},\"Elsewhere\":{\"a\":1}}}]}");
    a := instantiate_prefab(game, prefab);
    text := scene_to_string(*game.world, *game.assets);

    defer Prefab_Basic.free(text.data);
    expect_equal(override_count(*game.world, a), 0);

    // So the instance follows every one of them.
    other := prefab_game();

    defer destroy_game(other);
    add_prefab(other, "lamp.prefab", "{\"format\":\"jacket-scene\",\"root\":1,\"entities\":[{\"id\":1,\"components\":{\"Transform\":{},\"Light\":{\"intensity\":3,\"range\":4}}}]}");
    loaded := load_scene(other, text);

    assert(loaded.ok);
    tick(other, 1.0 / 60);
    light := get(*other.world, loaded.entities[0], Light);

    expect(light.intensity == 3 && light.range == 4, tprint("intensity % range %", light.intensity, light.range));
} @test

saving_a_prefab_keeps_what_nested_instances_changed :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    crate := prefab_named(game, "crate", .{});

    add(*game.world, crate, Light.{ intensity = 1 });
    crate_prefab := save_prefab(game, crate, "crate.prefab", write_file = false);
    room := prefab_named(game, "room", .{});
    inside := instantiate_prefab(game, crate_prefab, room);

    get(*game.world, inside, Light).intensity = 7;
    copy := instantiate_prefab(game, save_prefab(game, room, "room.prefab", write_file = false));

    for 1..3 tick(game, 1.0 / 60);

    expect_equal(prefab_intensity(game, prefab_child(game, copy, "crate")), 7);
} @test

saving_a_prefab_again_gives_copies_ids_of_their_own :: (t: *Test) {
    game := prefab_game();

    defer destroy_game(game);
    world := *game.world;
    lamp := prefab_lamp(game);

    save_prefab(game, lamp, "lamp.prefab", write_file = false);
    a := instantiate_prefab(game, find_prefab(game, "lamp.prefab"));
    old_id := get(world, prefab_child(game, lamp, "post"), Prefab_Instance).source_id;

    // Duplicate the post, and the bulb below it, inside the instance.
    second := copy_entity(world, prefab_child(game, lamp, "post"));

    set_name(game, second, "second post");
    set_name(game, children_of(world, second)[0], "second bulb");
    prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);

    ids: [..] s32;
    ids.allocator = temp;

    for name: string.["lamp", "post", "bulb", "second post", "second bulb"] {
        id := get(world, prefab_child(game, lamp, name), Prefab_Instance).source_id;
        for ids expect(it != id, tprint("% has the id of another entity", name));
        array_add(*ids, id);
    }

    expect_equal(ids[1], old_id); // the original keeps its place in the other instances

    // New and old instances both get the whole tree.
    sync_prefab_instances(game, prefab);

    for root: Entity.[instantiate_prefab(game, prefab), a] {
        post := prefab_child(game, root, "post");
        copy := prefab_child(game, root, "second post");

        assert(is_valid(post) && is_valid(copy));
        expect(parent_of(world, post) == root && parent_of(world, copy) == root);
        expect(parent_of(world, prefab_child(game, root, "bulb")) == post);
        expect(parent_of(world, prefab_child(game, root, "second bulb")) == copy);
    }
} @test
