// Ours: the saved colour theme, the picker on the command palette and its preview.
#import "Basic";
#import "Extensions/Testing";

// The theme the window is drawn in.
theme_of :: (ui: *UI_State) -> Theme {
    push_ui(ui);
    defer pop_ui();

    return theme().*;
}

settings_name_the_theme_and_earlier_names_still_work :: (t: *Test) {
    expect_equal(theme_id_of("dark"), "jacket-dark");
    expect_equal(theme_id_of("light"), "jacket-light");
    expect_equal(theme_id_of("nord"), "nord");

    nord, _ := bundled_theme("nord");
    dark, _ := bundled_theme("jacket-dark");
    light, _ := bundled_theme("jacket-light");

    expect_equal(saved_theme("nord").background, nord.background);
    expect_equal(saved_theme("light").background, light.background);
    expect_equal(saved_theme("no-such-theme").background, dark.background);
    expect_equal(saved_theme("").background, dark.background);
} @test

choosing_a_theme_applies_it_and_keeps_it_in_the_settings :: (t: *Test) {
    root := temp_dir(t);
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    ed.config_file = copy_string(tprint("%/settings.json", root));
    mounted(*ui, *ed, root);
    expect(choose_theme(*ed, "dracula"));
    frame(*ui);

    dracula, _ := bundled_theme("dracula");

    expect_equal(theme_of(*ui).background, dracula.background);
    expect_equal(ed.config.theme, "dracula");
    loaded := load_config(ed.config_file);

    defer free_json(*loaded);
    expect_equal(loaded.theme, "dracula");

    expect(!choose_theme(*ed, "no-such-theme"));
    expect_equal(ed.config.theme, "dracula");

    expect(choose_theme(*ed, DEFAULT_THEME_ID));
    expect_equal(ed.config.theme, DEFAULT_THEME_ID);
} @test

the_picker_previews_while_the_highlight_moves_and_escape_restores :: (t: *Test) {
    root := temp_dir(t);
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    expect(choose_theme(*ed, "nord"));
    frame(*ui);

    nord, _ := bundled_theme("nord");
    saved := theme_of(*ui).background;

    expect_equal(saved, nord.background);

    open_theme_picker(*ed);
    frame(*ui);

    expect_equal(find_label(*ui, "Nord").value, "selected");
    expect_equal(theme_of(*ui).background, nord.background); // opening shows nothing new

    themes := bundled_themes();
    next, _ := bundled_theme(themes[3].id);

    for themes if it.id == "nord" {
        next, _ = bundled_theme(themes[it_index + 1].id);
        break;
    }

    send_key(*ui, .ARROW_DOWN);
    frame(*ui);
    expect_equal(theme_of(*ui).background, next.background);
    expect_equal(ed.config.theme, "nord"); // a preview is not saved

    send_key(*ui, .ESCAPE);
    frame(*ui);
    expect_equal(theme_of(*ui).background, nord.background);
    expect_equal(ed.config.theme, "nord");
} @test

enter_in_the_picker_keeps_the_highlighted_theme :: (t: *Test) {
    root := temp_dir(t);
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    open_theme_picker(*ed);
    frame(*ui);
    send_text(*ui, "tokyo");
    frame(*ui);
    send_key(*ui, .ENTER);
    frame(*ui);

    tokyo, _ := bundled_theme("tokyo-night");

    expect_equal(ed.config.theme, "tokyo-night");
    expect_equal(theme_of(*ui).background, tokyo.background);
} @test
