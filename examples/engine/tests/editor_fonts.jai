// The font picker: which families it lists and in what order, how a search narrows them, the mark on a
// font that may not be shipped, and the picker and face menu driven through the inspector.

// A copy of `source` at `destination` whose OS/2 `fsType` says the font must not be embedded, as a font
// sold for documents only would. FreeType does not check table checksums, so the copy still loads.
write_restricted_font :: (source: string, destination: string) -> bool {
    data, ok := read_entire_file(source);
    if !ok return false;

    defer free(data.data);

    be16 :: (p: *u8) -> int {
        return ((cast(int) p[0]) << 8) | p[1];
    }
    be32 :: (p: *u8) -> int {
        return ((cast(int) p[0]) << 24) | ((cast(int) p[1]) << 16) | ((cast(int) p[2]) << 8) | p[3];
    }

    tables := be16(data.data + 4);
    found := false;

    for 0..tables - 1 {
        record := data.data + 12 + it * 16;

        if string.{ 4, record } != "OS/2" continue;

        os2 := data.data + be32(record + 8);
        os2[8] = 0;
        os2[9] = 2; // restricted license embedding
        found = true;
    }

    return found && write_entire_file(destination, data);
}

// Makes the folder of the test font the game's installed fonts, whatever the machine has installed: the test font is
// not in a system folder on every platform.
install_test_font :: (fonts: *Game_Fonts, folder: string) {
    Font_Module.free(*fonts.installed);
    fonts.installed = Font_Module.scan_font_folders(.[folder]);
    fonts.installed_scanned = true;
}

// A folder of project fonts holding a restricted copy of the test font, and the font's family. The
// folder's path is empty when there is no test font.
restricted_font_folder :: () -> Files.Temp_Dir, string {
    source_folder, family := test_font_folder();
    if !source_folder.count return .{}, "";

    source := environment_variable("JAIC_TEST_FONT_PATH");
    if !source.count source = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";

    folder, failure := Files.make_temp_dir("jacket-font-picker-");
    if Files.failed(failure) return .{}, "";

    if !write_restricted_font(source, Files.join(folder.path, "Restricted.ttf")) {
        Files.remove_temp_dir(*folder);
        return .{}, "";
    }

    return folder, family;
}

editor_fonts_list_the_default_then_project_then_installed_fonts :: () {
    folder, family := restricted_font_folder();
    if !expect(folder.path.count > 0, "no test font") return;

    defer Files.remove_temp_dir(*folder);

    source_folder, _ := test_font_folder();
    fonts := real_fonts(folder.path);

    defer free(*fonts);

    install_test_font(*fonts, source_folder);

    request: Pick_Request;
    current := add_font_choices(*request, *fonts, family);

    defer {
        for request.items {
            free(it.name.data);
            free(it.category.data);
            free(it.font_file.data);
            free(it.warning.data);
        }

        array_free(request.items);
    }

    expect(request.items.count >= 3);
    expect_equal(request.items[0].name, "Default");
    expect_equal(request.items[1].category, "Project fonts");
    expect_equal(request.items[1].name, family);
    expect_equal(current, 1); // the project's font comes first, so it is the one chosen

    // The project's copy may not be shipped; the installed original may.
    expect(request.items[1].warning.count > 0);

    installed := -1;

    for request.items {
        if it.category == "Installed fonts" && it.name == family installed = it_index;
        if it_index > 1 expect_equal(it.category, "Installed fonts");
    }

    expect(installed > 1);
    expect_equal(request.items[installed].warning, "");

    // A search keeps the families whose name, or list, has it.
    matches := 0;
    for request.items if pick_matches(it, family) matches += 1;

    expect(matches >= 2);
    expect(!pick_matches(request.items[0], "dejavu"));
    expect(pick_matches(request.items[1], "project"));

    for request.items expect(pick_matches(it, ""));
} @test @needs(.TEST_FONT)

editor_fonts_the_inspector_picks_a_family_and_a_face :: (t: *Test) {
    source_folder, family := test_font_folder();
    if !expect(family.count > 0, "no test font") return;

    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    install_test_font(*rig.game.fonts, source_folder);
    defer reset_inspector_state();

    e := spawn_with(*rig.game.world, Name.{ intern("Sign") }, Transform.{}, Text.{ text = intern("Hello") });

    inspector_select(*rig, "Sign");

    field := find_label(*rig.ui, "font");

    expect(field != null);

    click(*rig.ui, field);
    chrome_settle(*rig);

    // The list is open and starts with the default.
    expect(find_label(*rig.ui, "Default") != null);

    // Search for the family, so it is on screen however many fonts are installed, and pick it.
    send_text(*rig.ui, family);
    chrome_settle(*rig);

    row := find_label(*rig.ui, family);

    expect(row != null);

    click(*rig.ui, row);
    chrome_settle(*rig);

    text := get(*rig.game.world, e, Text);

    expect_equal(text.font, family);

    // The face menu lists the family's faces, when it has more than one; choosing one sets the weight.
    menu := find_label(*rig.ui, "font face");

    if menu {
        click(*rig.ui, menu);
        chrome_settle(*rig);

        bold := find_label(*rig.ui, "Bold");

        if bold {
            click(*rig.ui, bold);
            chrome_settle(*rig);
            expect_equal(get(*rig.game.world, e, Text).weight, 700);
            undo(rig.ed);
            undo(rig.ed);
            chrome_settle(*rig);
        }
    }

    // Undo puts the default back.
    undo(rig.ed);
    chrome_settle(*rig);
    expect_equal(get(*rig.game.world, e, Text).font, "");
} @test @needs(.TEST_FONT)
