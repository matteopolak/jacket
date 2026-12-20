// Ours: a settings file the editor cannot read or parse is never written over, and the editor says why.
#import "Basic";
#import "Extensions/Testing";

BROKEN_SETTINGS :: "{ \"tab_width\": 2,";

// The file's text, in temporary storage.
file_text :: (path: string) -> string {
    text, ok := read_entire_file(path,, temp);

    expect(ok);

    return text;
}

a_settings_file_that_does_not_parse_is_shown_and_left_alone :: (t: *Test) {
    root := temp_dir(t);
    path := tprint("%/settings.json", root);

    write_entire_file(path, BROKEN_SETTINGS);

    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    ed.config_file = copy_string(path);
    load_settings(*ed);
    expect(ed.config_problem.count > 0);
    mounted(*ui, *ed, root);

    badge := find_label(*ui, "Settings not saved");

    require(badge != null);
    click(*ui, badge);
    frame(*ui);
    expect_equal(active_document(*ed).path, absolute_path(path));

    // Neither choosing a theme nor closing the editor writes the file.
    expect(choose_theme(*ed, "dracula"));
    expect_equal(file_text(path), BROKEN_SETTINGS);
    free(*ui);
    close_editor(*ed);
    expect_equal(file_text(path), BROKEN_SETTINGS);
} @test

a_settings_file_that_loads_shows_no_warning :: (t: *Test) {
    root := temp_dir(t);
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    ed.config_file = copy_string(tprint("%/missing.json", root));
    load_settings(*ed);
    expect_equal(ed.config_problem, "");
    mounted(*ui, *ed, root);
    expect(find_label(*ui, "Settings not saved") == null);
} @test

saving_leaves_a_file_that_cannot_be_loaded :: (t: *Test) {
    root := temp_dir(t);
    path := tprint("%/settings.json", root);

    write_entire_file(path, BROKEN_SETTINGS);
    expect(save_config(.{}, path).count > 0);
    expect_equal(file_text(path), BROKEN_SETTINGS);

    // Something that cannot be read at all.
    folder := tprint("%/folder.json", root);

    make_directory_if_it_does_not_exist(folder);
    _, problem := load_config(folder);

    expect(problem.count > 0);
    expect(save_config(.{}, folder).count > 0);

    write_entire_file(path, "{ \"tab_width\": 2 }");
    expect_equal(save_config(.{ tab_width = 8 }, path), "");

    loaded, still := load_config(path);

    defer free_json(*loaded);

    expect_equal(still, "");
    expect_equal(loaded.tab_width, 8);
} @test

saving_keeps_a_link_to_the_settings :: (t: *Test) {
    root := temp_dir(t);
    target := tprint("%/real.json", root);
    link := tprint("%/link.json", root);

    write_entire_file(target, "{ \"tab_width\": 2 }");

    // Making a link needs a privilege on some Windows setups.
    if Fs.failed(Fs.make_link(link, "real.json")) return;

    expect_equal(save_config(.{ tab_width = 8 }, link), "");

    info, _ := Fs.stat(link, follow_links = false);

    expect(info.kind == .LINK);

    loaded, _ := load_config(target);

    defer free_json(*loaded);

    expect_equal(loaded.tab_width, 8);
} @test
