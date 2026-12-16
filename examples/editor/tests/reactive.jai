#import "Basic";
#import "Extensions/Testing";
// editor.jai is loaded once by native.jai in this test module.

// An editor over the files in `root`, mounted in `ui`, with no language server and no config file.
mounted :: (ui: *UI_State, ed: *Editor, root: string) {
    ed.ui = ui;
    ed.root = copy_string(root);

    push_ui(ui);
    init_state(ed);
    pop_ui();

    mount(ui, ed, build);
    frame(ui);
}

opening_a_file_shows_its_tab_text_and_status :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha\nbeta\n");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    expect(find_label(*ui, "No file open") != null);
    expect(find_label(*ui, "  a.txt") != null);

    click(*ui, find_label(*ui, "  a.txt"));
    frame(*ui);

    expect(find_label(*ui, "No file open") == null);
    expect_equal(find_label(*ui, "a.txt").value, "selected");
    expect_equal(find_role(*ui, .TEXT_EDITOR).value, "");
    expect(find_label(*ui, "Ln 1, Col 1") != null);
    expect(find_label(*ui, "modified") == null);
} @test

typing_updates_bindings_and_builds_no_widgets :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "  a.txt"));
    frame(*ui);
    click(*ui, find_role(*ui, .TEXT_EDITOR));
    frame(*ui);
    send_text(*ui, "x");
    frame(*ui);

    expect(find_label(*ui, "modified") != null);
    expect(find_label(*ui, "Ln 1, Col 7") != null);

    reset_stats(*ui);
    send_text(*ui, "y");
    frame(*ui);

    expect(find_label(*ui, "Ln 1, Col 8") != null);
    expect_equal(ui.stats.nodes_created, 0);
    expect_equal(ui.stats.nodes_destroyed, 0);
} @test

a_frame_with_no_change_does_no_work :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "  a.txt"));
    frame(*ui);
    frame(*ui);

    reset_stats(*ui);
    expect(!frame(*ui));
    expect_equal(ui.stats.computations, 0);
    expect_equal(ui.stats.nodes_measured, 0);
    expect_equal(ui.stats.nodes_painted, 0);
} @test

closing_a_tab_frees_its_document_after_the_frame :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha");
    write_entire_file(tprint("%/b.txt", root), "beta");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "  a.txt"));
    frame(*ui);
    click(*ui, find_label(*ui, "  b.txt"));
    frame(*ui);

    expect_equal(ed.docs.count, 2);
    expect_equal(find_role(*ui, .TEXT_EDITOR).value, "");

    // The close button of the active tab is the second "Close" in the tab bar.
    click(*ui, find_role(*ui, .BUTTON, 1));
    frame(*ui);

    expect_equal(ed.docs.count, 1);
    expect_equal(ed.retired.count, 1);
    expect(find_label(*ui, "b.txt") == null);
    expect_equal(find_label(*ui, "a.txt").value, "selected");

    reap_documents(*ed);
    expect_equal(ed.retired.count, 0);
} @test

search_marks_follow_the_query_and_the_text :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "one two one");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "  a.txt"));
    frame(*ui);

    set(ed.search_open, true);
    frame(*ui);
    set_search_query(*ed, "one");
    frame(*ui);
    expect_equal(ed.search_marks.count, 2);
    expect(find_label(*ui, "2 matches") != null);

    set(ed.search_regex, true);
    set_search_query(*ed, "t[a-z]+");
    frame(*ui);
    expect_equal(ed.search_marks.count, 1);

    set(ed.search_open, false);
    frame(*ui);
    expect_equal(ed.search_marks.count, 0);
} @test

a_folder_of_thousands_of_files_builds_only_the_rows_in_view :: (t: *Test) {
    root := temp_dir(t);

    for 0..1999 write_entire_file(tprint("%/f%.txt", root, 10000 + it), "x");

    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);

    expect(find_label(*ui, "  f10000.txt") != null);
    expect(find_label(*ui, "  f11999.txt") == null);
    expect(ui.stats.nodes_created - ui.stats.nodes_destroyed < 600);

    tree := find_role(*ui, .SCROLL);

    expect(tree != null);

    // The wheel takes the tree to its end, and the last file is built there.
    send_mouse_move(*ui, tree.rect.x + 10, tree.rect.y + 10);
    send_scroll(*ui, 0, 10_000_000);
    frame(*ui);

    expect(find_label(*ui, "  f11999.txt") != null);
    expect(find_label(*ui, "  f10000.txt") == null);
    expect(ui.stats.nodes_created - ui.stats.nodes_destroyed < 600);
} @test
