// The asset browser and the console, driven without a window: listing and navigation, filtering,
// sorting, creating, renaming and deleting files in a temporary folder, drag payloads, tile pictures,
// and the console's collapsing, filters, counts and following.

#import "Basic";
#import "Extensions/Linear";
#import "String";
#import "Extensions/Testing";
#import "Extensions/UI";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

Fs :: #import "Extensions/File";

// A browser over a fresh temporary folder holding `a.txt`, `b.png`, `scenes/level.scene` and `sub/`.
BrowserFixture :: struct {
    game: *Game;
    ed: *Editor;
    dir: Fs.Temp_Dir;
}

open_fixture :: (f: *BrowserFixture) {
    f.game = create_game(.{ window = false, threads = 0 });
    f.ed = create_editor(f.game, null, null, .{ demo_scene = false });

    dir, failure := Fs.make_temp_dir("jacket-browser-");

    assert(!Fs.failed(failure), "no temporary folder");
    f.dir = dir;

    Fs.write_text(Fs.join(dir.path, "a.txt"), "hello");
    Fs.write_text(Fs.join(dir.path, "b.png"), "not really a picture");
    Fs.make_dir(Fs.join(dir.path, "scenes"));
    Fs.make_dir(Fs.join(dir.path, "sub"));
    Fs.write_text(Fs.join(dir.path, "scenes/level.scene"), "{}");

    browser_set_root(f.ed, dir.path);
}

close_fixture :: (f: *BrowserFixture) {
    close_editor(f.ed);
    destroy_game(f.game);
    Fs.remove_temp_dir(*f.dir);
}

// A one-channel clip of the given samples.
make_clip :: (samples: [] float32) -> Audio_Clip {
    clip: Audio_Clip;
    for samples array_add(*clip.samples, it);
    return clip;
}

view_names :: (ed: *Editor) -> [..] string {
    names: [..] string;
    names.allocator = temp;
    for ed.browser.view array_add(*names, ed.browser.items[it].name);
    return names;
}

view_has :: (ed: *Editor, name: string) -> bool {
    for view_names(ed) if it == name return true;
    return false;
}

browser_lists_and_navigates_folders :: (t: *Test) {
    f: BrowserFixture;

    open_fixture(*f);
    defer close_fixture(*f);
    ed := f.ed;

    names := view_names(ed);

    expect_equal(names.count, 4);
    // Folders come first, then files by name.
    expect_equal(names[0], "scenes");
    expect_equal(names[1], "sub");
    expect_equal(names[2], "a.txt");
    expect_equal(names[3], "b.png");

    expect_equal(browser_open(ed, "d:scenes"), Open_Result.NAVIGATED);
    expect_equal(ed.browser.folder, "scenes");
    expect_equal(view_names(ed).count, 1);

    crumbs := browser_crumbs(ed);

    expect_equal(crumbs.count, 2);

    browser_up(ed);
    expect_equal(ed.browser.folder, "");
    expect_equal(view_names(ed).count, 4);
} @test

browser_filters_searches_and_sorts :: (t: *Test) {
    f: BrowserFixture;

    open_fixture(*f);
    defer close_fixture(*f);
    ed := f.ed;

    browser_set_type_filter(ed, 1); // scenes
    // A filter hides files of other types; folders stay so the user can still go deeper.
    expect(!view_has(ed, "a.txt"));
    expect(!view_has(ed, "b.png"));
    expect(view_has(ed, "scenes"));
    browser_set_type_filter(ed, 0);

    // Searching looks in the subfolders too.
    browser_set_search(ed, "level");
    expect_equal(view_names(ed).count, 1);
    expect_equal(view_names(ed)[0], "level.scene");
    browser_set_search(ed, "");
    expect_equal(view_names(ed).count, 4);

    browser_set_sort(ed, .NAME, false);
    browser_set_sort(ed, .NAME, true); // the same mode again flips the order
    expect(ed.browser.descending);
    names := view_names(ed);

    expect_equal(names[0], "sub"); // folders still first
    expect_equal(names[2], "b.png");
} @test

browser_creates_renames_duplicates_and_deletes :: (t: *Test) {
    f: BrowserFixture;

    open_fixture(*f);
    defer close_fixture(*f);
    ed := f.ed;

    folder := browser_create_folder(ed);

    expect_equal(folder, "New Folder");
    expect(Fs.is_directory(Fs.join(f.dir.path, "New Folder")));
    expect_equal(browser_create_folder(ed), "New Folder-1");

    material := browser_create_material(ed);

    expect_equal(material, "New Material.material");
    expect(Fs.exists(Fs.join(f.dir.path, material)));

    script := browser_create_script(ed, "player controller");

    expect_equal(script, "player controller.jai");
    text, failure := Fs.read_text(Fs.join(f.dir.path, script));

    defer free(text);
    expect(!Fs.failed(failure));
    expect(contains(text, "PlayerController"));
    expect(!contains(text, "$NAME$"));
    expect_equal(script_type_name("my script 2"), "MyScript2");
    expect_equal(script_type_name("!!"), "Script");

    scene := browser_create_scene(ed);

    expect(scene.count > 0);

    // Rename on disk, and refuse names that would escape the folder.
    expect(browser_rename(ed, "d:a.txt", "notes.txt"));
    expect(Fs.exists(Fs.join(f.dir.path, "notes.txt")));
    expect(!Fs.exists(Fs.join(f.dir.path, "a.txt")));
    expect(!browser_rename(ed, "d:notes.txt", "../escape.txt"));
    expect(!browser_rename(ed, "d:notes.txt", ""));

    expect(browser_duplicate(ed, "d:notes.txt"));
    expect_equal(view_names(ed).count, 10);

    // Moving into a folder.
    expect(browser_move_into(ed, "notes.txt", "sub"));
    expect(Fs.exists(Fs.join(f.dir.path, "sub/notes.txt")));

    // Deleting asks first; the question names the file.
    browser_ask_delete(ed, "d:b.png");
    expect_equal(ed.browser.pending, Pending_Action.DELETE);
    expect(contains(browser_question(ed), "b.png"));
    browser_cancel(ed);
    expect(Fs.exists(Fs.join(f.dir.path, "b.png")));

    browser_ask_delete(ed, "d:b.png");
    expect(browser_confirm(ed));
    expect(!Fs.exists(Fs.join(f.dir.path, "b.png")));
    expect(browser_delete(ed, "d:sub"));
    expect(!Fs.exists(Fs.join(f.dir.path, "sub")));
} @test

browser_notices_changes_by_counting_frames :: (t: *Test) {
    f: BrowserFixture;

    open_fixture(*f);
    defer close_fixture(*f);
    ed := f.ed;

    polls := ed.browser.polls;

    for 1..BROWSER_POLL_FRAMES * 2 browser_tick(ed);

    expect_equal(ed.browser.polls - polls, 2);

    Fs.write_text(Fs.join(f.dir.path, "late.txt"), "x");
    expect(!view_has(ed, "late.txt"));
    for 1..BROWSER_POLL_FRAMES browser_tick(ed);

    expect(view_has(ed, "late.txt"));
} @test

browser_drags_assets_and_files :: (t: *Test) {
    f: BrowserFixture;

    open_fixture(*f);
    defer close_fixture(*f);
    ed := f.ed;
    game := f.game;

    mesh := add_mesh(*game.assets, make_box(), "crate");
    _ := add_material(*game.assets, .{ base_color = .{ 1, 0, 0, 1 } }, "red");
    _ := add_clip(*game.assets, make_clip(.[0.1, -0.5, 0.25, 0.0]), "beep");

    browser_navigate_scene(ed, cast(s32) asset_type(Mesh).index);
    item: *Browser_Item;
    for ed.browser.view if ed.browser.items[it].name == "crate" item = *ed.browser.items[it];

    assert(item != null, "the mesh is not listed");

    payload := browser_payload(ed, item);

    expect_equal(payload.kind, "asset/mesh");
    index, generation := payload_handle(payload.id);

    expect_equal(index, mesh.index);
    expect_equal(generation, mesh.generation);
    expect(payload_asset_type(*payload) == asset_type(Mesh));

    browser_navigate_scene(ed, cast(s32) asset_type(Material).index);
    for ed.browser.view if ed.browser.items[it].name == "red" item = *ed.browser.items[it];

    expect_equal(browser_payload(ed, item).kind, "asset/material");

    browser_navigate_scene(ed, cast(s32) asset_type(Audio_Clip).index);
    for ed.browser.view if ed.browser.items[it].name == "beep" item = *ed.browser.items[it];

    expect_equal(browser_payload(ed, item).kind, "asset/audio");

    // A file that is not loaded is dragged by its path.
    browser_navigate(ed, "");
    for ed.browser.view if ed.browser.items[it].name == "a.txt" item = *ed.browser.items[it];

    file := browser_payload(ed, item);

    expect_equal(file.kind, "file");
    expect_equal(payload_path(*file), "a.txt");

    // Handles round-trip through the payload id.
    i2, g2 := payload_handle(pack_handle(7, 3));

    expect_equal(i2, cast(u32) 7);
    expect_equal(g2, cast(u32) 3);
} @test

browser_picks_tile_pictures :: (t: *Test) {
    f: BrowserFixture;

    open_fixture(*f);
    defer close_fixture(*f);
    ed := f.ed;
    game := f.game;

    add_material(*game.assets, .{ base_color = .{ 0, 1, 0, 1 } }, "green");
    tone := add_clip(*game.assets, make_clip(.[0.5, -1.0, 0.25, 0.0, 0.1, 0.2, 0.3, 0.4]), "tone");

    browser_navigate_scene(ed, cast(s32) asset_type(Material).index);
    material: *Browser_Item;
    for ed.browser.view if ed.browser.items[it].name == "green" material = *ed.browser.items[it];

    assert(material != null);
    // Until the picture is drawn the tile shows the base colour.
    visual := tile_visual(ed, material);

    expect(visual == .SWATCH || visual == .PICTURE);
    swatch := item_swatch(game, material);

    expect(swatch.g > 0.99 && swatch.r < 0.01);

    browser_navigate_scene(ed, cast(s32) asset_type(Audio_Clip).index);
    clip: *Browser_Item;
    for ed.browser.view if ed.browser.items[it].name == "tone" clip = *ed.browser.items[it];

    expect(tile_visual(ed, clip) == .WAVEFORM);

    browser_navigate(ed, "");

    for ed.browser.view {
        item := *ed.browser.items[it];
        expect(tile_visual(ed, item) == .ICON);
    }

    // The waveform keeps the loudest sample of each bucket.
    peaks: [2] float;

    waveform_peaks(get(*game.assets.clips, tone), peaks);

    expect(peaks[0] > 0.99);
} @test

browser_opens_files_by_type :: (t: *Test) {
    f: BrowserFixture;

    open_fixture(*f);
    defer close_fixture(*f);
    ed := f.ed;

    expect_equal(browser_open(ed, "d:sub"), Open_Result.NAVIGATED);
    browser_up(ed);

    // A scene asks before it replaces the open one.
    browser_navigate(ed, "scenes");
    expect_equal(browser_open(ed, "d:scenes/level.scene"), Open_Result.CONFIRM);
    expect_equal(ed.browser.pending, Pending_Action.LOAD_SCENE);
    browser_cancel(ed);
    expect_equal(ed.browser.pending, Pending_Action.NONE);

    // A file the editor cannot open is shown, not run.
    browser_up(ed);
    expect_equal(browser_open(ed, "d:a.txt"), Open_Result.SHOWN);
} @test

browser_status_names_the_selection :: (t: *Test) {
    f: BrowserFixture;

    open_fixture(*f);
    defer close_fixture(*f);
    ed := f.ed;

    expect(contains(browser_status(ed), "4 items"));
    browser_select_key(ed, "d:a.txt");
    expect(contains(browser_status(ed), "a.txt"));
    expect_equal(format_size(812), "812 B");
    expect(contains(format_size(4300), "KB"));
} @test

console_collapses_filters_and_counts :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    console_clear(ed);
    log("tick");
    log("tick");
    log("tick");
    log("careful", level = .WARNING);
    log("broken", level = .ERROR);
    log("tick");

    counts := console_counts();

    expect_equal(counts[cast(int) Log_Level.INFO], 4);
    expect_equal(counts[cast(int) Log_Level.WARNING], 1);
    expect_equal(counts[cast(int) Log_Level.ERROR], 1);

    // Identical neighbours fold into one row with a count.
    rows := console_rows(ed);

    expect_equal(rows.count, 4);
    expect_equal(rows[0].count, 3);
    expect_equal(rows[3].count, 1);

    ed.console.collapse = false;
    console_changed(ed);
    expect_equal(console_rows(ed).count, 6);
    ed.console.collapse = true;
    console_changed(ed);

    // A hidden level leaves the counts alone and the rows shorter.
    ed.console.show_info = false;
    console_changed(ed);
    expect_equal(console_rows(ed).count, 2);
    expect_equal(console_counts()[cast(int) Log_Level.INFO], 4);
    ed.console.show_info = true;

    set_contents(*ed.console_filter, "BRO");
    console_changed(ed);
    rows = console_rows(ed);
    expect_equal(rows.count, 1);
    expect_equal(log_entries[rows[0].first].text, "broken");
    set_contents(*ed.console_filter, "");
    console_changed(ed);

    console_select(ed, 0);
    expect_equal(console_selected_index(ed), rows[0].first);
    expect(contains(console_all_text(ed), "careful"));

    console_clear(ed);
    expect_equal(console_rows(ed).count, 0);
} @test

console_follows_the_newest_line_until_scrolled_up :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    console_clear(ed);
    expect(console_at_end(0, 100, 200)); // everything fits
    expect(console_at_end(300, 500, 200));
    expect(!console_at_end(100, 500, 200));

    console_follow_from_scroll(ed, 100, 500, 200);
    expect(!ed.console.follow);
    console_follow_from_scroll(ed, 300, 500, 200);
    expect(ed.console.follow);

    // New lines ask for a scroll only while following.
    log("one");
    console_poll(ed);
    expect(ed.console.scroll_pending);
    ed.console.scroll_pending = false;
    ed.console.follow = false;
    log("two");
    console_poll(ed);
    expect(!ed.console.scroll_pending);
} @test

console_clears_when_play_starts :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    console_clear(ed);
    log("before play");
    console_poll(ed);

    ed.console.clear_on_play = false;
    editor_play(ed);
    console_poll(ed);
    expect(log_entries.count > 0);
    editor_stop(ed);
    console_poll(ed);

    ed.console.clear_on_play = true;
    log("before second play");
    console_poll(ed);
    editor_play(ed);
    console_poll(ed);
    for log_entries expect(it.text != "before second play");

    editor_stop(ed);
} @test
