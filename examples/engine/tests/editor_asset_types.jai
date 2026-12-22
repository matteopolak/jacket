// Asset references survive what the editor does to a scene, for every registered asset type.

#import "Basic";
#import "Extensions/Testing";
#import "String";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

// An editor over a headless game with a lamp whose property clip is "fade".
clip_scene :: () -> *Game, *Editor, Entity {
    game := create_game(.{ window = false, threads = 0 });
    ed := create_editor(game, null, null, .{ demo_scene = false });
    lib := enable_animation(game);

    clip: Property_Clip;

    add_key(*add_track(*clip, "Light.intensity").curve, 0, 1);
    handle := add_property_clip(lib, clip, "fade");

    e := spawn_with(*game.world, Name.{ intern("lamp") }, Transform.{}, Light.{}, Property_Animator.{ clip = handle });

    return game, ed, e;
}

// The name of the clip the only animator in the world refers to ("" for none).
animator_clip :: (game: *Game) -> string {
    lib := animation_library(game);

    for view: query(*game.world, .[Property_Animator]) {
        for column(view, Property_Animator) return name_of(*lib.assets.property_clips, it.clip);
    }

    return "";
}

// Reopening: another game, whose clips were added in another order.
clip_survives_save_and_reload :: (t: *Test) {
    game, ed, e := clip_scene();

    defer destroy_game(game);
    defer close_editor(ed);

    text := scene_to_string(*game.world, *game.assets);

    defer free(text);

    reopened := create_game(.{ window = false, threads = 0 });

    defer destroy_game(reopened);
    lib := enable_animation(reopened);

    add_property_clip(lib, .{}, "other");
    add_property_clip(lib, .{}, "fade");

    expect(load_scene(reopened, text).ok);
    expect_equal(animator_clip(reopened), "fade");
} @test

clip_survives_copy_and_paste :: (t: *Test) {
    game, ed, e := clip_scene();

    defer destroy_game(game);
    defer close_editor(ed);

    text := serialize_entity(*game.world, *game.assets, e);

    defer free(text);

    clear(*game.world);
    expect(is_valid(deserialize_entity(game, text)));
    expect_equal(animator_clip(game), "fade");
} @test

clip_survives_undoing_a_delete :: (t: *Test) {
    game, ed, e := clip_scene();

    defer destroy_game(game);
    defer close_editor(ed);

    expect(delete_entity(ed, e));
    expect(undo(ed));
    expect_equal(animator_clip(game), "fade");
} @test

clip_survives_stopping_play :: (t: *Test) {
    game, ed, e := clip_scene();

    defer destroy_game(game);
    defer close_editor(ed);

    editor_play(ed);
    editor_stop(ed);
    expect_equal(animator_clip(game), "fade");
} @test

// A missing or unreadable clip is reported, and saving the scene again keeps the reference.
clip_that_cannot_be_read_is_kept :: (t: *Test) {
    dir, failure := Fs.make_temp_dir("jacket-clip-");

    assert(!Fs.failed(failure), "no temporary folder");
    defer Fs.remove_temp_dir(*dir);
    Fs.write_text(Fs.join(dir.path, "bad.anim"), "{\"format\":");

    for name: string.["gone.anim", "bad.anim"] {
        game, ed := editor_at(dir.path);

        defer destroy_game(game);
        defer close_editor(ed);

        result := load_scene(game, tprint("{\"version\":1,\"entities\":[{\"id\":0,\"components\":{\"Name\":{\"text\":\"lamp\"},\"Property_Animator\":{\"clip\":\"%\"}}}]}", name));

        expect(result.ok);
        expect_equal(result.warnings, 1);

        saved := scene_to_string(*game.world, *game.assets);

        defer free(saved);
        expect(contains(saved, name));
    }
} @test

// Scenes saved before clips were assets hold two pool numbers, which name nothing in a new run.
a_scene_with_a_raw_handle_still_loads :: (t: *Test) {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);

    result := load_scene(game, "{\"version\":1,\"entities\":[{\"id\":0,\"components\":{\"Name\":{\"text\":\"lamp\"},\"Property_Animator\":{\"clip\":{\"index\":0,\"generation\":1},\"speed\":2}}}]}");

    expect(result.ok);
    expect_equal(result.warnings, 1);

    animator := get(*game.world, find_entity(*game.world, "lamp"), Property_Animator);

    assert(animator != null);
    expect_equal(animator.speed, 2.0);
    expect_equal(animator.clip.generation, cast(u32) 0);
} @test

#scope_file

editor_at :: (root: string) -> *Game, *Editor {
    game := create_game(.{ window = false, threads = 0 });
    game.assets.root = copy_string(root,, temp);
    return game, create_editor(game, null, null, .{ demo_scene = false });
}
