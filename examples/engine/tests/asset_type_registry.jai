// A game's own asset type, registered once, is saved, loaded, copied, undone and listed with no
// change to the engine.

#import "Basic";
#import "String";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

a_registered_type_is_saved_loaded_copied_undone_and_listed :: (t: *Test) {
    speech_register();

    dir, failure := Fs.make_temp_dir("jacket-asset-type-");

    assert(!Fs.failed(failure), "no temporary folder");
    defer Fs.remove_temp_dir(*dir);
    Fs.write_text(Fs.join(dir.path, "intro.speech"), "Hello.\nGoodbye.");

    game, ed := speech_editor(dir.path);

    defer destroy_game(game);
    defer close_editor(ed);

    speech := load_asset(*game.assets, Speech, "intro.speech");

    expect(is_valid(speech));

    e := spawn_with(*game.world, Name.{ intern("guide") }, Speaker.{ speech = speech });

    // Save and reload: the file is read when the scene names it.
    text := scene_to_string(*game.world, *game.assets);

    defer free(text);
    expect(contains(text, "intro.speech"));

    reopened, reopened_ed := speech_editor(dir.path);

    defer destroy_game(reopened);
    defer close_editor(reopened_ed);

    result := load_scene(reopened, text);

    expect(result.ok && result.warnings == 0);
    expect_equal(spoken(reopened), "Hello.|Goodbye.");

    // Copy and paste.
    copied := serialize_entity(*game.world, *game.assets, e);

    defer free(copied);
    pasted := deserialize_entity(game, copied);

    expect(get(*game.world, pasted, Speaker).speech == speech);

    // Undoing a delete.
    select_only(ed, e);
    expect(delete_entity(ed, e));
    expect(undo(ed));
    restored := find_entity(*game.world, "guide");

    assert(is_valid(restored), "undo did not bring the entity back");
    expect(get(*game.world, restored, Speaker).speech == speech);
    select_only(ed, restored);

    // The asset pane lists it, drags it and assigns it.
    type := asset_type(Speech);

    browser_navigate_scene(ed, cast(s32) type.index);

    item: *Browser_Item;
    for ed.browser.view if ed.browser.items[it].name == "intro.speech" item = *ed.browser.items[it];

    assert(item != null, "the speech is not listed");
    expect_equal(item.detail, "2 lines");
    expect_equal(item_badge(item.*), "SPCH");

    payload := browser_payload(ed, item);

    expect_equal(payload.kind, "asset/speech");
    expect(payload_asset_type(*payload) == type);

    get(*game.world, restored, Speaker).speech = .{};
    entries := asset_entries(game, type);

    expect(assign_asset(ed, entries[0]));
    expect(get(*game.world, restored, Speaker).speech == speech);

    // A copy made in the pane is an asset of its own.
    expect(browser_duplicate(ed, item.key));
    expect_equal(asset_entries(game, type).count, 2);
} @test

a_reference_that_cannot_be_read_is_reported_and_kept :: (t: *Test) {
    speech_register();

    dir, failure := Fs.make_temp_dir("jacket-asset-type-");

    assert(!Fs.failed(failure), "no temporary folder");
    defer Fs.remove_temp_dir(*dir);
    Fs.write_text(Fs.join(dir.path, "broken.speech"), "");

    game, ed := speech_editor(dir.path);

    defer destroy_game(game);
    defer close_editor(ed);

    for name: string.["gone.speech", "broken.speech"] {
        clear(*game.world);

        scene := tprint("{\"version\":1,\"entities\":[{\"id\":0,\"components\":{\"Name\":{\"text\":\"guide\"},\"Speaker\":{\"speech\":\"%\"}}}]}", name);
        result := load_scene(game, scene);

        expect(result.ok);
        expect_equal(result.warnings, 1);

        saved := scene_to_string(*game.world, *game.assets);

        defer free(saved);
        expect(contains(saved, name));
    }

    // Once the file can be read, the waiting reference holds the asset.
    Fs.write_text(Fs.join(dir.path, "broken.speech"), "Back.");
    expect(load_asset_file(*game.assets, asset_type(Speech), "broken.speech"));
    expect_equal(spoken(game), "Back.");
} @test

// What `register_components` checks: a handle no registered type owns is named with its member.
a_handle_of_an_unregistered_type_is_found :: (t: *Test) {
    path, handle := unregistered_asset_member(type_info(Forgetful));

    expect_equal(path, "inner.voice");
    assert(handle != null);
    expect_equal(handle_target(handle).name, "Unregistered");

    path, handle = unregistered_asset_member(type_info(Careful));
    expect(handle == null);
} @test

#scope_file

Speech :: struct {
    text: string;
}

speech_release :: (speech: *Speech) {
    free(speech.text);
}

Speaker :: struct {
    speech: Handle(Speech);
}

Unregistered :: struct {}

Forgetful :: struct {
    inner: struct {
        voice: Handle(Unregistered);
    }
}

Careful :: struct {
    voice: Handle(Unregistered); @transient
}

speech_register :: () {
    register_asset_type(Speech, "speech", speech_release, label = "Speeches", badge = "SPCH", extensions = .["speech"],
                        load = (bytes: string, speech: *Speech) -> bool {
                            if !bytes.count return false;
                            speech.text = copy_string(bytes);
                            return true;
                        },
                        describe = (speech: *Speech) -> (string, s64) {
                            lines := split(speech.text, "\n",, temp).count;
                            return tprint("% lines", lines), lines;
                        },
                        copy = (speech: *Speech) -> Speech {
                            return .{ copy_string(speech.text) };
                        });
    component_info(Speaker); // a scene can name it before anything spawns one
}

// A headless game and editor whose assets are read from `root`.
speech_editor :: (root: string) -> *Game, *Editor {
    game := create_game(.{ window = false, threads = 0 });
    game.assets.root = copy_string(root,, temp);
    return game, create_editor(game, null, null, .{ demo_scene = false });
}

// The lines the only speaker in the world has to say.
spoken :: (game: *Game) -> string {
    for view: query(*game.world, .[Speaker]) {
        for column(view, Speaker) {
            speech := get(asset_pool(*game.assets, Speech), it.speech);
            if speech return replace(speech.text, "\n", "|",, temp);
        }
    }

    return "";
}
