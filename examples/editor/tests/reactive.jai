#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
// editor.jai is loaded once by native.jai in this test module.

// An editor over the files in `root`, mounted in `ui`, with no language server and no config file.
mounted :: (ui: *UI_State, ed: *Editor, root: string, layout := "", groups := "") {
    ed.ui = ui;
    ed.root = copy_string(root);
    if layout.count ed.config.layout = copy_string(layout);
    if groups.count ed.config.groups = copy_string(groups);

    push_ui(ui);
    init_state(ed);
    pop_ui();

    mount(ui, ed, build);
    frame(ui);
}

// The editor's tab with this name: the dock's pane headers are tabs too.
// The `occurrence`th tab named `name`, counting from the left.
find_tab :: (ui: *UI_State, name: string, occurrence: int = 0) -> *Node {
    index := 0;
    node := find_role(ui, .TAB, index);

    for 0..63 {
        if !node return null;

        if node.label == name {
            if occurrence == 0 return node;

            occurrence -= 1;
        }

        index += 1;
        node = find_role(ui, .TAB, index);
    }

    return null;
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
    expect(find_label(*ui, "file a.txt") != null);

    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);

    expect(find_label(*ui, "No file open") == null);
    expect_equal(find_tab(*ui, "a.txt").value, "selected");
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
    click(*ui, find_label(*ui, "file a.txt"));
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
    click(*ui, find_label(*ui, "file a.txt"));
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
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);
    click(*ui, find_label(*ui, "file b.txt"));
    frame(*ui);

    expect_equal(ed.docs.count, 2);
    expect_equal(find_role(*ui, .TEXT_EDITOR).value, "");

    // The close button of the active tab ends its tab.
    second := find_tab(*ui, "b.txt");

    click(*ui, second.children[second.children.count - 1]);
    frame(*ui);

    expect_equal(ed.docs.count, 1);
    expect_equal(ed.retired.count, 1);
    expect(find_tab(*ui, "b.txt") == null);
    expect_equal(find_tab(*ui, "a.txt").value, "selected");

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
    click(*ui, find_label(*ui, "file a.txt"));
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

    expect(find_label(*ui, "file f10000.txt") != null);
    expect(find_label(*ui, "file f11999.txt") == null);
    expect(ui.stats.nodes_created - ui.stats.nodes_destroyed < 600);

    tree := find_role(*ui, .SCROLL);

    expect(tree != null);

    // The wheel takes the tree to its end, and the last file is built there.
    send_mouse_move(*ui, tree.rect.x + 10, tree.rect.y + 10);
    send_scroll(*ui, 0, 10_000_000);
    frame(*ui);

    expect(find_label(*ui, "file f11999.txt") != null);
    expect(find_label(*ui, "file f10000.txt") == null);
    expect(ui.stats.nodes_created - ui.stats.nodes_destroyed < 600);
} @test

// Right-click a node.
right_click :: (ui: *UI_State, node: *Node) {
    send_mouse_move(ui, node.rect.x + node.rect.w / 2, node.rect.y + node.rect.h / 2);
    send_mouse_down(ui, .RIGHT);
    send_mouse_up(ui, .RIGHT);
    frame(ui);
    frame(ui);
}

right_clicking_a_tree_row_opens_its_menu :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    right_click(*ui, find_label(*ui, "file a.txt"));

    expect(find_label(*ui, "Rename…") != null);
    expect(find_label(*ui, "Delete") != null);
    expect(find_label(*ui, "Copy Relative Path") != null);
    expect_equal(ed.target_path, tprint("%/a.txt", root));
    expect(!ed.target_directory);

    click(*ui, find_label(*ui, "Rename…"));
    frame(*ui);

    // The name is edited in the tree row, selected up to the extension.
    field := find_role(*ui, .TEXT_FIELD);

    expect(ed.entry_mode == .RENAME && field != null && ui.focus == field);
    expect(!peek(ed.quick_open_open));
    expect_equal(contents(*ed.entry_name), "a.txt");
    expect_equal(selected_text(*ed.entry_name), "a");
} @test

creating_renaming_and_deleting_files_follow_the_tree_and_the_tabs :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    ed.trash_folder = tprint("%/bin", root);
    mounted(*ui, *ed, root);

    // A new file is made in the folder of the target and opens in a tab.
    set_target(*ed, root, true);
    begin_new_entry(*ed, false);
    frame(*ui);
    frame(*ui);
    send_text(*ui, "fresh.txt");
    send_key(*ui, .ENTER);
    frame(*ui);

    expect(file_exists(tprint("%/fresh.txt", root)));
    expect_equal(ed.docs.count, 1);
    expect(find_label(*ui, "file fresh.txt") != null);
    expect(ed.entry_mode == .NONE && find_role(*ui, .TEXT_FIELD) == null);

    // A name that is taken, or holds a slash, is refused and the row stays, with the reason under it.
    begin_new_entry(*ed, false);
    frame(*ui);
    frame(*ui);
    send_text(*ui, "fresh.txt");
    send_key(*ui, .ENTER);
    frame(*ui);
    expect(ed.entry_mode == .NEW_FILE);
    expect(find_label(*ui, "fresh.txt already exists") != null);
    set_contents(*ed.entry_name, "a/b");
    send_key(*ui, .ENTER);
    frame(*ui);
    expect(ed.entry_mode == .NEW_FILE);
    expect(find_label(*ui, "A name cannot be empty or hold a slash") != null);
    send_key(*ui, .ESCAPE);
    frame(*ui);
    expect(ed.entry_mode == .NONE && find_role(*ui, .TEXT_FIELD) == null);

    // Renaming moves the file and the open tab with it.
    set_target(*ed, tprint("%/fresh.txt", root), false);
    begin_rename(*ed);
    frame(*ui);
    frame(*ui);
    set_contents(*ed.entry_name, "renamed.txt");
    send_key(*ui, .ENTER);
    frame(*ui);

    expect(file_exists(tprint("%/renamed.txt", root)) && !file_exists(tprint("%/fresh.txt", root)));
    expect_equal(active_document(*ed).name, "renamed.txt");
    expect_equal(active_document(*ed).path, tprint("%/renamed.txt", root));
    expect(find_label(*ui, "file renamed.txt") != null);

    // Delete moves the file to the trash folder.
    set_target(*ed, tprint("%/a.txt", root), false);
    expect(trash_entry(*ed));
    frame(*ui);

    expect(!file_exists(tprint("%/a.txt", root)));
    expect(find_label(*ui, "file a.txt") == null);
    expect(Str.contains(peek(ed.status), "trash"));
} @test

renaming_a_file_the_target_spells_another_way_renames_its_tab :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    open_document(*ed, tprint("%/a.txt", root));

    // The tab holds the file's canonical path; the target is the same file, written with a `.` name in it.
    set_target(*ed, tprint("%/./a.txt", root), false);
    expect(rename_entry(*ed, "b.txt"));
    frame(*ui);

    expect(file_exists(tprint("%/b.txt", root)));
    expect_equal(ed.docs.count, 1);
    expect_equal(active_document(*ed).name, "b.txt");
} @test

the_palette_runs_commands_from_the_keyboard :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    // A file is open, so the empty pane's own "Open File…" and "Open Folder…" actions are not on screen.
    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);
    expect(find_label(*ui, "Open Folder…") == null);

    send_key(*ui, cast(Key_Code) #char "P", .{ ctrl = true, super = true, shift = true });
    frame(*ui);

    expect(find_label(*ui, "Open Folder…") != null);

    // Every command is in the list, which scrolls: the last one is past the lines that show, and the arrow keys reach it.
    last := EDITOR_COMMANDS[EDITOR_COMMANDS.count - 1].label;

    expect(find_label(*ui, last) == null);

    for 1..EDITOR_COMMANDS.count - 1 send_key(*ui, .ARROW_DOWN);

    frame(*ui);
    frame(*ui);

    require(find_label(*ui, last) != null);
    expect_equal(find_label(*ui, last).value, "selected");
    expect(find_label(*ui, "Open Folder…") == null);

    for 1..EDITOR_COMMANDS.count - 1 send_key(*ui, .ARROW_UP);

    frame(*ui);
    frame(*ui);

    expect_equal(find_label(*ui, "Open File…").value, "selected");

    send_text(*ui, "linenum");
    frame(*ui);
    expect(find_label(*ui, "Open Folder…") == null);

    before := peek(ed.line_numbers);

    send_key(*ui, .ENTER);
    frame(*ui);

    expect(peek(ed.line_numbers) != before);
    expect(find_label(*ui, "Toggle Line Numbers") == null);
} @test

the_problems_pane_lists_diagnostics_and_a_click_moves_the_caret :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha\nbeta\n");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);

    // The pane is closed, and stays closed when diagnostics arrive.
    expect(!dock_is_open(ed.dock, "problems"));

    doc := active_document(*ed);

    doc.diagnostics, _ = from_json(Json_Value, "[{\"range\":{\"start\":{\"line\":1,\"character\":2},\"end\":{\"line\":1,\"character\":4}},\"severity\":2,\"message\":\"unused name\"}]");
    bump(doc.diagnostics_rev);
    frame(*ui);
    frame(*ui);

    expect(!dock_is_open(ed.dock, "problems"));
    expect(find_label(*ui, "1 problem") == null);

    // The counts in the status bar open it.
    click(*ui, find_label(*ui, "Problems"));
    frame(*ui);

    expect(dock_is_open(ed.dock, "problems"));
    expect(find_label(*ui, "1 problem") != null);

    row := find_label(*ui, "unused name   a.txt:2:3");

    expect(row != null);
    click(*ui, row);
    frame(*ui);

    expect_equal(doc.edit.cursor, 8);
} @test

tab_menu_closes_the_other_tabs_that_are_saved :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha");
    write_entire_file(tprint("%/b.txt", root), "beta");
    write_entire_file(tprint("%/c.txt", root), "gamma");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);

    for name: string.["a.txt", "b.txt", "c.txt"] {
        click(*ui, find_label(*ui, tprint("file %", name)));
        frame(*ui);
    }

    // Edit b so it has unsaved text, then close the others from c's menu.
    click(*ui, find_tab(*ui, "b.txt"));
    frame(*ui);
    insert_text(*ed.docs[1].edit, "!");
    sync_doc(ed.docs[1]);

    right_click(*ui, find_tab(*ui, "c.txt"));
    expect(find_label(*ui, "Close Others") != null);

    click(*ui, find_label(*ui, "Close Others"));
    frame(*ui);

    expect_equal(ed.docs.count, 2);
    expect_equal(ed.docs[0].name, "b.txt");
    expect_equal(ed.docs[1].name, "c.txt");
    expect_equal(active_document(*ed).name, "c.txt");
} @test

#if OS == .MACOS || OS == .LINUX {
    open_in_terminal_starts_a_shell_in_the_folder_and_shows_its_output :: (t: *Test) {
        root := temp_dir(t);

        make_directory_if_it_does_not_exist(tprint("%/sub", root));
        ui := headless(.{ width = 900, height = 600 });
        ed: Editor;

        defer {
            free(*ui);
            close_editor(*ed);
        }

        mounted(*ui, *ed, root);
        expect(!dock_is_open(ed.dock, "terminal"));

        set_target(*ed, tprint("%/sub", root), true);
        open_terminal_here(*ed);
        frame(*ui);

        expect(dock_is_open(ed.dock, "terminal"));
        expect(ed.terminal_started);
        expect(find_label(*ui, "terminal") != null);

        Term.send_input(*ed.terminal, "printf 'at:%s\\n' \"$(basename \"$PWD\")\"\r");

        found := false;

        for 1..300 {
            ui.now += 0.1;
            frame(*ui);

            for row: 0..ed.terminal.grid.rows - 1 {
                text := Term.row_text(*ed.terminal.grid, row);

                if Str.contains(text, "at:sub") found = true;

                free(text.data);
            }

            if found break;

            sleep_milliseconds(10);
        }

        expect(found);

        // A second use moves the running shell instead of starting another.
        shell := ed.terminal.child.pid;

        set_target(*ed, root, true);
        open_terminal_here(*ed);
        expect_equal(ed.terminal.child.pid, shell);
    } @test
}

hover_text_is_a_popup_under_the_caret_and_goes_with_the_caret :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha\nbeta\ngamma\n");
    ui := headless(.{ width = 900, height = 600, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);
    frame(*ui);

    doc := active_document(*ed);

    move_caret(*doc.edit, 8);
    sync_doc(doc);
    frame(*ui);

    ed.hover = copy_string("identity :: (value: int) -> int");
    ed.hover_doc = doc;
    ed.hover_cursor = doc.edit.cursor;
    ed.hover_version = doc.edit.buffer.version;
    bump(ed.popup_rev);
    frame(*ui);
    frame(*ui);

    hover := find_label(*ui, "identity :: (value: int) -> int");

    require(hover != null);
    expect(is_open(ed.hover_popup));
    expect(hover.rect.y >= doc.edit.caret_rect.y + doc.edit.caret_rect.h);
    expect(hover.rect.x >= doc.edit.caret_rect.x - 1);

    // Moving the caret takes the popup down.
    move_caret(*doc.edit, 0);
    sync_doc(doc);
    clear_language_popup(*ed);
    frame(*ui);
    frame(*ui);

    expect(find_label(*ui, "identity :: (value: int) -> int") == null);
    expect(!is_open(ed.hover_popup));
} @test

a_workspace_edit_changes_open_and_unopened_files_with_one_undo_each :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "old and old\nold\n");
    write_entire_file(tprint("%/b.txt", root), "x old y\n");
    ui := headless(.{ width = 900, height = 600, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);

    a := tprint("%/a.txt", root);
    b := tprint("%/b.txt", root);
    json := tprint("{\"changes\":{%:[{\"range\":{\"start\":{\"line\":0,\"character\":0},\"end\":{\"line\":0,\"character\":3}},\"newText\":\"fresh\"},{\"range\":{\"start\":{\"line\":0,\"character\":8},\"end\":{\"line\":0,\"character\":11}},\"newText\":\"fresh\"},{\"range\":{\"start\":{\"line\":1,\"character\":0},\"end\":{\"line\":1,\"character\":3}},\"newText\":\"fresh\"}],%:[{\"range\":{\"start\":{\"line\":0,\"character\":2},\"end\":{\"line\":0,\"character\":5}},\"newText\":\"fresh\"}]}}", Lsp.quote(Lsp.uri(a)), Lsp.quote(Lsp.uri(b)));
    edit, error := from_json(Json_Value, json);

    defer free_json(*edit);
    expect_equal(error.kind, Json_Error_Kind.NONE);

    edits, files := apply_workspace_edit(*ed, *edit);

    expect_equal(edits, 4);
    expect_equal(files, 2);
    expect_equal(ed.docs.count, 2);
    expect_equal(active_document(*ed).name, "a.txt");
    expect_equal(contents(*ed.docs[0].edit), "fresh and fresh\nfresh\n");
    expect_equal(contents(*ed.docs[1].edit), "x fresh y\n");
    expect(is_dirty(ed.docs[0]) && is_dirty(ed.docs[1]));
    expect_equal(read_text_of(b), "x old y\n");

    // One undo takes back a file's whole change, and leaves the other alone.
    expect(undo_edit(*ed.docs[0].edit));
    expect_equal(contents(*ed.docs[0].edit), "old and old\nold\n");
    expect_equal(contents(*ed.docs[1].edit), "x fresh y\n");
} @test

read_text_of :: (path: string) -> string {
    text, ok := read_entire_file(path);
    if !ok return "";

    defer free(text.data);

    return copy_string(text,, temp);
}

the_rename_prompt_opens_at_the_caret_and_closes_on_escape :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha beta\n");
    ui := headless(.{ width = 900, height = 600, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);
    frame(*ui);

    doc := active_document(*ed);

    move_caret(*doc.edit, 3);
    sync_doc(doc);
    frame(*ui);

    set_contents(*ed.rename_field, "alpha");
    ed.rename_open = true;
    bump(ed.popup_rev);
    frame(*ui);
    frame(*ui);

    expect(is_open(ed.rename_popup));
    expect(find_label(*ui, "Rename symbol") != null);
    expect(find_label(*ui, "Rename symbol").rect.y >= doc.edit.caret_rect.y + doc.edit.caret_rect.h);

    send_key(*ui, .ESCAPE);
    frame(*ui);
    frame(*ui);

    expect(!ed.rename_open);
    expect(!is_open(ed.rename_popup));
} @test

polling_the_watcher_repaints_nothing :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);

    ed.watcher_initialized = init(*ed.watcher, on_file_change, *ed);
    ed.watching = ed.watcher_initialized && add_directories(*ed.watcher, root);
    expect(ed.watching, "the watcher starts on the test folder");

    push_ui(*ui);
    restart_poll(*ed);
    pop_ui();
    frame(*ui);
    frame(*ui);

    // The poll timer fires and arms the next one; the status bar and everything else have no reason to draw again.
    for 1..5 {
        ui.now += 1.0;
        expect(!frame(*ui), "a poll that finds nothing draws nothing");
        expect(ui.timers.count > 0, "the next poll is armed");
    }
} @test

resting_the_mouse_on_a_word_shows_its_diagnostics_and_moving_off_hides_them :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha beta gamma\nsecond line\n");
    ui := headless(.{ width = 900, height = 600, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);
    frame(*ui);

    doc := active_document(*ed);

    // An error on "beta" (bytes 6 to 10) and a warning on the same range.
    doc.diagnostics, _ = from_json(Json_Value, "[{\"range\":{\"start\":{\"line\":0,\"character\":6},\"end\":{\"line\":0,\"character\":10}},\"severity\":1,\"message\":\"no such name\"},{\"range\":{\"start\":{\"line\":0,\"character\":6},\"end\":{\"line\":0,\"character\":10}},\"severity\":2,\"message\":\"unused\"}]");
    bump(doc.diagnostics_rev);
    frame(*ui);
    frame(*ui);

    editor := find_role(*ui, .TEXT_EDITOR);
    word := text_range_rect(*ui, editor, 6, 10);

    send_mouse_move(*ui, word.x + word.w / 2, word.y + word.h / 2);
    frame(*ui);

    // Not yet: the pointer has to rest.
    for 1..2 {
        ui.now += 0.1;
        frame(*ui);
    }

    expect(find_label(*ui, "no such name") == null);

    for 1..4 {
        ui.now += 0.1;
        frame(*ui);
    }

    expect(find_label(*ui, "no such name") != null);
    expect(find_label(*ui, "unused") != null);
    expect(find_label(*ui, "no such name").rect.y >= word.y + word.h);

    // A step toward the popup is still on the word's side of the gap; far away is not.
    send_mouse_move(*ui, word.x + word.w / 2, word.y + word.h + 4);

    for 1..3 {
        ui.now += 0.1;
        frame(*ui);
    }

    expect(find_label(*ui, "no such name") != null);

    send_mouse_move(*ui, 700, 400);

    for 1..4 {
        ui.now += 0.1;
        frame(*ui);
    }

    expect(find_label(*ui, "no such name") == null);
    expect(!is_open(ed.mouse_hover.popup));
} @test

the_servers_answer_opens_the_popup_for_a_word_with_no_diagnostics :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha beta gamma\nsecond line\n");
    ui := headless(.{ width = 900, height = 600, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);
    frame(*ui);

    word := text_range_rect(*ui, find_role(*ui, .TEXT_EDITOR), 6, 10);

    send_mouse_move(*ui, word.x + word.w / 2, word.y + word.h / 2);

    for 1..6 {
        ui.now += 0.1;
        frame(*ui);
    }

    // The request went out when the pointer had rested; the server has not answered, so nothing shows.
    expect(!is_open(ed.mouse_hover.popup));

    ed.mouse_hover.request = 7;

    answer, _ := from_json(Json_Value, "{\"contents\":{\"kind\":\"markdown\",\"value\":\"```jai\\nbeta :: 1\\n```\\n\\nThe second word.\"},\"range\":{\"start\":{\"line\":0,\"character\":6},\"end\":{\"line\":0,\"character\":10}}}");

    defer free_json(*answer);

    push_ui(*ui);
    mouse_hover_reply(*ed, *answer);
    pop_ui();
    frame(*ui);
    frame(*ui);

    expect(is_open(ed.mouse_hover.popup));
    expect(find_label(*ui, "The second word.") != null);
    expect(find_label(*ui, "```jai") == null);

    send_mouse_move(*ui, 700, 400);

    for 1..4 {
        ui.now += 0.1;
        frame(*ui);
    }

    expect(!is_open(ed.mouse_hover.popup));
} @test

an_answer_for_a_word_the_pointer_left_opens_nothing :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha beta gamma\nsecond line\n");
    ui := headless(.{ width = 900, height = 600, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);
    frame(*ui);

    editor := find_role(*ui, .TEXT_EDITOR);
    word := text_range_rect(*ui, editor, 6, 10);

    send_mouse_move(*ui, word.x + word.w / 2, word.y + word.h / 2);
    frame(*ui);
    ed.mouse_hover.request = 7;

    other := text_range_rect(*ui, editor, 11, 16);

    send_mouse_move(*ui, other.x + other.w / 2, other.y + other.h / 2);
    frame(*ui);

    answer, _ := from_json(Json_Value, "{\"contents\":\"beta\"}");

    defer free_json(*answer);

    expect(ed.mouse_hover.request == 0);
    push_ui(*ui);
    mouse_hover_reply(*ed, *answer);
    pop_ui();
    frame(*ui);

    expect(!is_open(ed.mouse_hover.popup));
} @test

splitting_shows_the_same_document_on_both_sides_and_the_keyboard_follows_the_click :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha");
    write_entire_file(tprint("%/b.txt", root), "beta\nbeta\nbeta");
    write_entire_file(tprint("%/c.txt", root), "gamma");
    ui := headless(.{ width = 1100, height = 600, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);

    for name: string.["a.txt", "b.txt"] {
        click(*ui, find_label(*ui, tprint("file %", name)));
        frame(*ui);
    }

    expect_equal(split_count(*ed.groups), 1);

    // The tab in use stays on the left and the same document opens on the right, which has the keyboard.
    split_editor(*ed);
    frame(*ui);
    frame(*ui);

    b := ed.docs[1];

    expect_equal(split_count(*ed.groups), 2);
    expect(in_group(ed.docs[0], 0) && !in_group(ed.docs[0], 1));
    expect(in_group(b, 0) && in_group(b, 1));
    expect_equal(peek(ed.focus_group), 1);
    expect_equal(active_document(*ed).name, "b.txt");
    expect_equal(peek(ed.shown[0]), b.id);
    expect_equal(peek(ed.shown[1]), b.id);

    // The tab shows on both sides, and the document has a view on each.
    left := find_tab(*ui, "a.txt");
    first := find_tab(*ui, "b.txt");

    require(left != null && first != null);
    expect(find_role(*ui, .TEXT_EDITOR, 0).rect.x < find_role(*ui, .TEXT_EDITOR, 1).rect.x);
    expect(find_tab(*ui, "b.txt", 1) != null);

    // Each view has its own caret; typing on the right shows on the left, and the left caret moves along.
    move_caret(*b.edit, 6);
    click(*ui, find_role(*ui, .TEXT_EDITOR, 1));
    frame(*ui);
    move_caret(view_in(b, 1), 0);
    send_text(*ui, "XYZ");
    frame(*ui);
    frame(*ui);

    expect_equal(contents(*b.edit), "XYZbeta\nbeta\nbeta");
    expect_equal(b.edit.cursor, 9);
    expect_equal(view_in(b, 1).cursor, 3);
    expect(b.edit.scroll_y == 0);

    // A click in the left text gives that side the keyboard, and its caret is the one the editor acts on.
    click(*ui, find_role(*ui, .TEXT_EDITOR, 0));
    frame(*ui);
    expect_equal(peek(ed.focus_group), 0);
    expect(view(b) == *b.edit);

    // A file opened from the tree goes to the side that has the keyboard.
    click(*ui, find_label(*ui, "file c.txt"));
    frame(*ui);
    expect(in_group(ed.docs[2], 0) && !in_group(ed.docs[2], 1));

    // Closing the tab on one side leaves the document on the other, without asking about its changes.
    click(*ui, find_tab(*ui, "b.txt"));
    frame(*ui);
    close_active(*ed);
    frame(*ui);
    frame(*ui);

    expect_equal(ed.docs.count, 3);
    expect(!in_group(b, 0) && in_group(b, 1));
    expect(is_dirty(b));
    expect_equal(peek(ed.focus_group), 0);

    // Sending a tab across, and closing the last tab of the right side, takes the split away.
    click(*ui, find_tab(*ui, "c.txt"));
    frame(*ui);
    move_to_other_group(*ed);
    frame(*ui);
    expect(!in_group(ed.docs[2], 0) && in_group(ed.docs[2], 1));

    close_document(*ed, ed.docs[2]);
    close_document(*ed, ed.docs[1]);
    frame(*ui);
    frame(*ui);

    expect_equal(split_count(*ed.groups), 1);
    expect_equal(peek(ed.focus_group), 0);
    expect_equal(ed.docs.count, 1);
} @test

// Press on a tab and drag it to a point, then release.
drag_tab_to :: (ui: *UI_State, tab: *Node, x: float, y: float) {
    send_mouse_move(ui, tab.rect.x + 10, tab.rect.y + tab.rect.h / 2);
    send_mouse_down(ui);
    frame(ui);
    send_mouse_move(ui, x, y);
    frame(ui);
    frame(ui);
    send_mouse_up(ui);
    frame(ui);
    frame(ui);
}

dragging_tabs_reorders_them_and_moves_them_between_the_sides :: (t: *Test) {
    root := temp_dir(t);

    for name: string.["a.txt", "b.txt", "c.txt", "d.txt"] write_entire_file(tprint("%/%", root, name), name);

    ui := headless(.{ width = 1100, height = 600, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);

    for name: string.["a.txt", "b.txt", "c.txt", "d.txt"] {
        click(*ui, find_label(*ui, tprint("file %", name)));
        frame(*ui);
    }

    // Dragging a tab onto the left half of another puts it in front.
    c := find_tab(*ui, "c.txt");
    a := find_tab(*ui, "a.txt");

    drag_tab_to(*ui, c, a.rect.x + a.rect.w * 0.2, a.rect.y + a.rect.h / 2);

    expect_equal(ed.docs[0].name, "c.txt");
    expect_equal(ed.docs[1].name, "a.txt");
    expect_equal(ed.docs.count, 4);
    expect(find_tab(*ui, "c.txt").rect.x < find_tab(*ui, "a.txt").rect.x);
    expect_equal(active_document(*ed).name, "c.txt"); // pressing a tab picks it

    // Dragging onto the editor's right half opens the split and moves the tab there.
    expect_equal(split_count(*ed.groups), 1);

    body := find_role(*ui, .TEXT_EDITOR, 0);

    drag_tab_to(*ui, find_tab(*ui, "a.txt"), body.rect.x + body.rect.w * 0.9, body.rect.y + body.rect.h / 2);
    frame(*ui);

    a_doc := find_document_named(*ed, "a.txt");

    expect_equal(split_count(*ed.groups), 2);
    expect(!in_group(a_doc, 0) && in_group(a_doc, 1));
    expect_equal(peek(ed.focus_group), 1);

    // A tab dragged onto the other side's strip goes there, in front of the tab it is dropped on.
    right_a := find_tab(*ui, "a.txt");
    d := find_tab(*ui, "d.txt");

    require(right_a != null && d != null);

    drag_tab_to(*ui, d, right_a.rect.x + right_a.rect.w * 0.2, right_a.rect.y + right_a.rect.h / 2);

    d_doc := find_document_named(*ed, "d.txt");

    expect(!in_group(d_doc, 0) && in_group(d_doc, 1));
    expect(find_tab(*ui, "d.txt").rect.x < find_tab(*ui, "a.txt").rect.x);

    // Dragging the last tab of the right side back to the left strip closes the split.
    left := find_tab(*ui, "b.txt");

    drag_tab_to(*ui, find_tab(*ui, "a.txt"), left.rect.x + left.rect.w * 0.8, left.rect.y + left.rect.h / 2);
    drag_tab_to(*ui, find_tab(*ui, "d.txt"), find_tab(*ui, "b.txt").rect.x + 2, find_tab(*ui, "b.txt").rect.y + 8);
    frame(*ui);
    frame(*ui);

    expect_equal(split_count(*ed.groups), 1);
    expect_equal(ed.docs.count, 4);
    expect_equal(documents_in(*ed, 0), 4);
} @test

find_document_named :: (ed: *Editor, name: string) -> *Document {
    for ed.docs if it.name == name return it;

    return null;
}

the_zoom_keys_zoom_the_editor_and_are_kept_in_the_configuration :: (t: *Test) {
    root := temp_dir(t);

    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    expect_equal(ui_zoom(*ui), 1.0);

    send_key(*ui, cast(Key_Code) #char "=", primary_mods());
    frame(*ui);

    expect_equal(ui_zoom(*ui), 1.1);
    expect_equal(ed.config.ui_zoom, 1.1);

    send_key(*ui, cast(Key_Code) #char "-", primary_mods());
    send_key(*ui, cast(Key_Code) #char "-", primary_mods());
    frame(*ui);

    expect_equal(ui_zoom(*ui), 0.9);

    send_key(*ui, cast(Key_Code) #char "0", primary_mods());
    frame(*ui);

    expect_equal(ui_zoom(*ui), 1.0);
    expect_equal(ed.config.ui_zoom, 1.0);

    // The palette lists the same steps.
    send_key(*ui, cast(Key_Code) #char "P", primary_mods(true));
    frame(*ui);
    send_text(*ui, "zoom");
    frame(*ui);
    expect(find_label(*ui, "Zoom In") != null);
    expect(find_label(*ui, "Zoom Out") != null);
    send_key(*ui, .ESCAPE);
    frame(*ui);

    zoom_in(*ed);
    expect_equal(ui_zoom(*ui), 1.1);
    zoom_out(*ed);
    zoom_in(*ed);
    zoom_in(*ed);
    expect_equal(ui_zoom(*ui), 1.25);
    zoom_reset(*ed);
    expect_equal(ui_zoom(*ui), 1.0);
} @test

// Make the files a.txt to e.txt in `root`.
write_files :: (root: string) {
    for name: string.["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"] write_entire_file(tprint("%/%", root, name), name);
}

// An editor with the files a.txt to e.txt open, in the first group.
with_files :: (ui: *UI_State, ed: *Editor, root: string, layout := "", groups := "") {
    mounted(ui, ed, root, layout, groups);

    for name: string.["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"] {
        click(ui, find_label(ui, tprint("file %", name)));
        frame(ui);
    }
}

// The text of the `index`th group in the order the splits show them.
group_text :: (ui: *UI_State, index: int) -> *Node {
    return find_role(ui, .TEXT_EDITOR, index);
}

// The group numbers from left to right and top to bottom, as text: "0 1 2".
group_order :: (ed: *Editor) -> string {
    text: string;

    for split_leaves(*ed.groups) text = tprint("%1%2%", text, ifx it_index then " " else "", it);

    return text;
}

// Drop the tab of `name` on the `fx`, `fy` part of the text of group `index` (0 to 1 each way).
drop_tab_on_group :: (ui: *UI_State, name: string, index: int, fx: float, fy: float) {
    text := group_text(ui, index);

    drag_tab_to(ui, find_tab(ui, name), text.rect.x + text.rect.w * fx, text.rect.y + text.rect.h * fy);
}

tabs_dropped_on_edges_split_the_editor_as_often_as_wanted :: (t: *Test) {
    root := temp_dir(t);

    write_files(root);
    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    with_files(*ui, *ed, root);
    expect_equal(split_count(*ed.groups), 1);

    // The right edge opens a group on the right.
    drop_tab_on_group(*ui, "e.txt", 0, 0.9, 0.5);
    expect_equal(group_order(*ed), "0 1");
    expect(in_group(find_document_named(*ed, "e.txt"), 1) && !in_group(find_document_named(*ed, "e.txt"), 0));
    expect(group_text(*ui, 1).rect.x > group_text(*ui, 0).rect.x + 100);

    // The bottom edge of that group opens one under it: a row with a column in it.
    drop_tab_on_group(*ui, "d.txt", 1, 0.9, 0.5);
    expect_equal(group_order(*ed), "0 1 2");
    drop_tab_on_group(*ui, "c.txt", 1, 0.5, 0.9);
    expect_equal(group_order(*ed), "0 1 3 2");
    expect(group_text(*ui, 2).rect.y > group_text(*ui, 1).rect.y + 100);
    expect_near(group_text(*ui, 2).rect.x, group_text(*ui, 1).rect.x, 1);

    // The left edge of that lower group opens one before it, and the top edge one above the first.
    drop_tab_on_group(*ui, "b.txt", 2, 0.1, 0.5);
    expect_equal(split_count(*ed.groups), 5);
    expect(group_text(*ui, 2).rect.x < group_text(*ui, 3).rect.x);
    expect_near(group_text(*ui, 2).rect.y, group_text(*ui, 3).rect.y, 1);

    drop_tab_on_group(*ui, "a.txt", 4, 0.5, 0.1);
    expect(split_count(*ed.groups) >= 5);

    // Every group shows one tab, and nothing overlaps.
    for 0..split_count(*ed.groups) - 1 {
        for other: 0..split_count(*ed.groups) - 1 {
            if other <= it continue;

            a := group_text(*ui, it).rect;
            b := group_text(*ui, other).rect;
            apart := a.x + a.w <= b.x + 1 || b.x + b.w <= a.x + 1 || a.y + a.h <= b.y + 1 || b.y + b.h <= a.y + 1;

            expect(apart, tprint("groups % and % overlap", it, other));
        }
    }
} @test

dropping_a_tab_in_the_middle_moves_it_into_the_group :: (t: *Test) {
    root := temp_dir(t);

    write_files(root);
    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    with_files(*ui, *ed, root);
    drop_tab_on_group(*ui, "e.txt", 0, 0.9, 0.5);
    drop_tab_on_group(*ui, "d.txt", 0, 0.5, 0.5); // the middle of the group it is already in
    expect_equal(split_count(*ed.groups), 2);

    drop_tab_on_group(*ui, "d.txt", 1, 0.5, 0.5); // the middle of the other one
    expect_equal(split_count(*ed.groups), 2);
    expect(in_group(find_document_named(*ed, "d.txt"), 1) && !in_group(find_document_named(*ed, "d.txt"), 0));
    expect_equal(documents_in(*ed, 1), 2);
} @test

the_only_tab_of_a_group_dropped_on_its_own_edge_changes_nothing :: (t: *Test) {
    root := temp_dir(t);

    write_files(root);
    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    with_files(*ui, *ed, root);
    drop_tab_on_group(*ui, "e.txt", 0, 0.9, 0.5);
    drop_tab_on_group(*ui, "e.txt", 1, 0.9, 0.5);

    expect_equal(group_order(*ed), "0 1");
    expect_equal(documents_in(*ed, 1), 1);
} @test

splitting_down_and_right_nests_the_groups :: (t: *Test) {
    root := temp_dir(t);

    write_files(root);
    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    with_files(*ui, *ed, root);
    split_editor(*ed);
    split_editor_down(*ed);
    split_editor(*ed);
    frame(*ui);
    frame(*ui);

    expect_equal(split_count(*ed.groups), 4);
    expect_equal(group_order(*ed), "0 1 2 3");

    // 0 | (1 over (2 | 3))
    expect(group_text(*ui, 1).rect.x > group_text(*ui, 0).rect.x);
    expect(group_text(*ui, 2).rect.y > group_text(*ui, 1).rect.y);
    expect(group_text(*ui, 3).rect.x > group_text(*ui, 2).rect.x);
    expect_equal(peek(ed.focus_group), 3);

    // The menu and the palette have the split down command too.
    items: [..] Menu_Entry;
    items.allocator = temp;
    fill_view_menu(*ed, *items);

    found := false;

    for items if it.label == "Split Editor Down" found = true;

    expect(found);
} @test

closing_the_last_tab_of_a_group_removes_it_and_collapses_the_split :: (t: *Test) {
    root := temp_dir(t);

    write_files(root);
    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    with_files(*ui, *ed, root);
    drop_tab_on_group(*ui, "e.txt", 0, 0.9, 0.5);
    drop_tab_on_group(*ui, "d.txt", 1, 0.9, 0.5);
    drop_tab_on_group(*ui, "c.txt", 1, 0.5, 0.9);
    expect_equal(group_order(*ed), "0 1 3 2");

    wide := group_text(*ui, 0).rect.w;

    // The group on the right goes, and the column beside the first one takes its room.
    close_document(*ed, find_document_named(*ed, "d.txt"));
    frame(*ui);
    frame(*ui);

    expect_equal(split_count(*ed.groups), 3);
    expect(!split_has(*ed.groups, 2));
    expect_equal(group_order(*ed), "0 1 3");
    expect(group_text(*ui, 1).rect.w > wide);

    close_document(*ed, find_document_named(*ed, "c.txt"));
    frame(*ui);
    frame(*ui);

    expect_equal(group_order(*ed), "0 1");
    expect_near(group_text(*ui, 1).rect.h, group_text(*ui, 0).rect.h, 2); // the column became one pane beside the first
    expect_near(group_text(*ui, 1).rect.y, group_text(*ui, 0).rect.y, 2);

    close_document(*ed, find_document_named(*ed, "e.txt"));
    frame(*ui);
    frame(*ui);

    expect_equal(group_order(*ed), "0");
    expect_near(group_text(*ui, 0).rect.w, wide * 2, wide * 0.1); // alone, it has the whole width again
    expect_equal(peek(ed.focus_group), 0);
} @test

editor_groups_keep_their_ratio_when_the_window_resizes :: (t: *Test) {
    root := temp_dir(t);

    write_files(root);
    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    two_thirds := "{\"axis\":\"horizontal\",\"ratio\":0.6666667,\"first\":{\"leaf\":0},\"second\":{\"leaf\":1}}";

    // The split comes back with a file in each group, since a group with none would close.
    config: Config;
    config.groups = copy_string(two_thirds);
    config.files_root = copy_string(root);

    entries: [..] Group_Files;

    for group: 0..1 {
        entry := array_add(*entries);
        entry.group = group;

        files: [..] string;

        array_add(*files, copy_string(ifx group == 0 then "a.txt" else "e.txt"));
        entry.files = files;
    }

    config.group_files = entries;

    mounted_from(*ui, *ed, root, config);
    expect_equal(split_count(*ed.groups), 2);
    expect_equal(documents_in(*ed, 1), 1);

    for width: float.[1400, 2000, 1000, 760, 1400] {
        resize(*ui, width, 900);
        frame(*ui);
        frame(*ui);

        left := group_text(*ui, 0).rect;
        right := group_text(*ui, 1).rect;

        expect_near(left.w / (left.w + right.w), 0.6666667, 0.01);
    }

    // The ratio drag moves it and the new one is kept the same way.
    left := group_text(*ui, 0).rect;
    x := left.x + left.w + 2;

    send_mouse_move(*ui, x, left.y + 200);
    send_mouse_down(*ui);
    frame(*ui);
    send_mouse_move(*ui, x - 300, left.y + 200);
    frame(*ui);
    send_mouse_up(*ui);
    frame(*ui);

    left = group_text(*ui, 0).rect;
    right := group_text(*ui, 1).rect;

    expect_near(left.w / (left.w + right.w), 0.6666667 - 300.0 / (left.w + right.w), 0.02);
    kept := left.w / (left.w + right.w);

    resize(*ui, 1800, 900);
    frame(*ui);
    frame(*ui);

    left = group_text(*ui, 0).rect;
    right = group_text(*ui, 1).rect;
    expect_near(left.w / (left.w + right.w), kept, 0.01);
} @test

the_side_panels_of_the_dock_keep_their_width_when_the_window_resizes :: (t: *Test) {
    root := temp_dir(t);

    write_files(root);
    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    with_files(*ui, *ed, root);

    before := group_text(*ui, 0).rect.x; // where the editor starts: the files panel's width

    resize(*ui, 1000, 900);
    frame(*ui);
    frame(*ui);

    expect_near(group_text(*ui, 0).rect.x, before, 1);
} @test

the_layout_round_trips_through_the_configuration :: (t: *Test) {
    root := temp_dir(t);

    write_files(root);
    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    with_files(*ui, *ed, root);
    drop_tab_on_group(*ui, "e.txt", 0, 0.9, 0.5);
    drop_tab_on_group(*ui, "d.txt", 1, 0.5, 0.9);
    drop_tab_on_group(*ui, "c.txt", 0, 0.1, 0.5);

    // Drag the divider between the first two.
    first := group_text(*ui, 0).rect;
    x := first.x + first.w + 2;

    send_mouse_move(*ui, x, first.y + 200);
    send_mouse_down(*ui);
    frame(*ui);
    send_mouse_move(*ui, x + 90, first.y + 200);
    frame(*ui);
    send_mouse_up(*ui);
    frame(*ui);

    order := group_order(*ed);
    dividers: [..] UI_Rect;
    dividers.allocator = temp;

    for 0..15 {
        divider := find_role(*ui, .SEPARATOR, it);

        if divider array_add(*dividers, divider.rect);
    }

    expect(dividers.count >= 4);

    save_layout(*ed);

    expect(ed.config.groups.count > 0);

    // The text goes through the configuration file as it is.
    path := tprint("%/config.json", root);

    expect_equal(save_config(ed.config, path), "");

    loaded := load_config(path);
    other_ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    other: Editor;

    defer {
        free(*other_ui);
        close_editor(*other);
    }

    mounted_from(*other_ui, *other, root, loaded);
    frame(*other_ui);

    expect_equal(group_order(*other), order);

    for dividers {
        got := find_role(*other_ui, .SEPARATOR, it_index);

        require(got != null);
        expect_near(got.rect.x, it.x, 2);
        expect_near(got.rect.y, it.y, 2);
        expect_near(got.rect.w, it.w, 2);
        expect_near(got.rect.h, it.h, 2);
    }
} @test

a_layout_saved_before_editor_groups_had_their_own_tree_still_loads :: (t: *Test) {
    ui := headless(.{ width = 1100, height = 600, system_fonts = true });
    ed: Editor;
    root := temp_dir(t);

    defer {
        free(*ui);
        close_editor(*ed);
    }

    old := "{\"areas\":[{\"root\":{\"axis\":\"horizontal\",\"ratio\":0.2,\"first\":{\"tabs\":[\"files\"]},\"second\":{\"axis\":\"horizontal\",\"ratio\":0.5,\"first\":{\"tabs\":[\"editor\"]},\"second\":{\"tabs\":[\"editor2\"]}}}}]}";

    write_entire_file(tprint("%/a.txt", root), "alpha");
    mounted(*ui, *ed, root, old);
    frame(*ui);

    expect_equal(split_count(*ed.groups), 1);
    expect(dock_is_open(ed.dock, "files") && dock_is_open(ed.dock, "editor"));
    expect(find_label(*ui, "No file open") != null);
} @test

an_unusable_saved_shape_leaves_one_group :: (t: *Test) {
    ui := headless(.{ width = 1100, height = 600, system_fonts = true });
    ed: Editor;
    root := temp_dir(t);

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root, "", "{\"leaf\":99}");

    expect_equal(group_order(*ed), "0");
} @test

closing_an_editor_group_hands_its_tabs_to_the_group_beside_it :: (t: *Test) {
    root := temp_dir(t);

    write_files(root);
    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    with_files(*ui, *ed, root);
    drop_tab_on_group(*ui, "e.txt", 0, 0.9, 0.5);
    drop_tab_on_group(*ui, "d.txt", 1, 0.9, 0.5);
    expect_equal(group_order(*ed), "0 1 2");

    set(ed.focus_group, 1);
    close_group(*ed);
    frame(*ui);
    frame(*ui);

    expect_equal(split_count(*ed.groups), 2);
    expect_equal(ed.docs.count, 5);
    expect(!split_has(*ed.groups, 1));

    for ed.docs expect(it.sides != 0, tprint("% has a group", it.name));
} @test

// The configuration `ed` saves, read back from a file as the next run reads it.
saved_config :: (t: *Test, ed: *Editor) -> Config {
    save_layout(ed);

    path := tprint("%/config.json", temp_dir(t));

    expect_equal(save_config(ed.config, path), "");

    return load_config(path);
}

// An editor over `root` that starts from `config`, which it owns from here on.
mounted_from :: (ui: *UI_State, ed: *Editor, root: string, config: Config) {
    ed.ui = ui;
    ed.root = copy_string(root);
    ed.config = config;

    push_ui(ui);
    init_state(ed);
    pop_ui();

    mount(ui, ed, build);
    frame(ui);
}

// The names of the tabs of group `group`, in order, as text: "a.txt b.txt".
group_tabs :: (ed: *Editor, group: int) -> string {
    text: string;

    for ed.docs if in_group(it, group) text = tprint("%1%2%", text, ifx text.count then " " else "", it.name);

    return text;
}

// Two groups over the files a.txt to e.txt: c.txt and e.txt in the second, b.txt in front in the first. The first
// editor is closed and its configuration returned.
two_groups_saved :: (t: *Test, root: string) -> Config {
    write_files(root);

    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    with_files(*ui, *ed, root);
    drop_tab_on_group(*ui, "e.txt", 0, 0.9, 0.5);
    drop_tab_on_group(*ui, "c.txt", 1, 0.5, 0.5);
    click(*ui, find_tab(*ui, "b.txt"));
    frame(*ui);

    expect_equal(group_order(*ed), "0 1");

    config := saved_config(t, *ed);

    free(*ui);
    close_editor(*ed);

    return config;
}

split_groups_come_back_with_their_open_files :: (t: *Test) {
    root := temp_dir(t);
    config := two_groups_saved(t, root);

    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted_from(*ui, *ed, root, config);
    frame(*ui);

    expect_equal(group_order(*ed), "0 1");
    expect_equal(group_tabs(*ed, 0), "a.txt b.txt d.txt");
    expect_equal(group_tabs(*ed, 1), "e.txt c.txt");
    expect_equal(find_document(*ed, peek(ed.shown[0])).name, "b.txt");
    expect_equal(find_document(*ed, peek(ed.shown[1])).name, "c.txt");
    expect(find_label(*ui, "No file open") == null);
} @test

a_file_deleted_between_runs_is_not_reopened :: (t: *Test) {
    root := temp_dir(t);
    config := two_groups_saved(t, root);

    require(!Fs.failed(Fs.remove_tree(tprint("%/d.txt", root))));

    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted_from(*ui, *ed, root, config);
    frame(*ui);

    expect_equal(group_tabs(*ed, 0), "a.txt b.txt");
    expect_equal(group_tabs(*ed, 1), "e.txt c.txt");
} @test

a_group_left_with_no_file_is_dropped :: (t: *Test) {
    root := temp_dir(t);
    config := two_groups_saved(t, root);

    require(!Fs.failed(Fs.remove_tree(tprint("%/c.txt", root))));
    require(!Fs.failed(Fs.remove_tree(tprint("%/e.txt", root))));

    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted_from(*ui, *ed, root, config);
    frame(*ui);

    expect_equal(split_count(*ed.groups), 1);
    expect_equal(group_tabs(*ed, 0), "a.txt b.txt d.txt");
} @test

a_split_saved_without_files_loads_as_one_group :: (t: *Test) {
    root := temp_dir(t);

    write_files(root);

    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    // A configuration from before the open files were saved: the split is there, the files are not.
    config: Config;
    config.groups = copy_string("{\"axis\":\"horizontal\",\"ratio\":0.5,\"first\":{\"leaf\":0},\"second\":{\"leaf\":1}}");

    mounted_from(*ui, *ed, root, config);
    frame(*ui);

    expect_equal(split_count(*ed.groups), 1);
    expect(find_label(*ui, "No file open") != null);
} @test

files_saved_for_another_folder_are_not_opened :: (t: *Test) {
    root := temp_dir(t);
    config := two_groups_saved(t, root);
    other := tprint("%/other", root);

    require(!Fs.failed(Fs.make_dir(other)));
    write_files(other);

    ui := headless(.{ width = 1400, height = 900, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted_from(*ui, *ed, other, config);
    frame(*ui);

    expect_equal(ed.docs.count, 0);
    expect_equal(split_count(*ed.groups), 1);
} @test

// The rounded panel around `node`: its nearest ancestor with an outline.
panel_around :: (node: *Node) -> *Node {
    at := node;

    for 0..63 {
        if !at || at.style.border > 0 break;

        at = at.parent;
    }

    return at;
}

// Checks that `panel` is drawn as one rounded rectangle with the theme's thin outline and that nothing opaque is painted
// over its four edges afterwards.
expect_outlined_panel :: (ui: *UI_State, panel: *Node) {
    push_ui(ui);
    t := theme();

    pop_ui();

    require(panel != null, "the area has a panel with an outline");
    expect(panel.style.radius == t.panel_radius);
    expect(panel.style.border > 0 && panel.style.border <= 1);
    expect(panel.style.border_color == t.panel_outline);

    r := panel.rect;
    edges := Vec2.[.{ r.x + 0.5, r.y + r.h / 2 }, .{ r.x + r.w - 0.5, r.y + r.h / 2 }, .{ r.x + r.w / 2, r.y + 0.5 }, .{ r.x + r.w / 2, r.y + r.h - 0.5 }];

    drawn := -1;

    for ui.draw.cmds {
        if it.kind == .RECT && it.border > 0 && abs(it.rect.x - r.x) <= 0.5 && abs(it.rect.y - r.y) <= 0.5 && abs(it.rect.w - r.w) <= 0.5 && abs(it.rect.h - r.h) <= 0.5 drawn = it_index;
    }

    require(drawn >= 0, "the panel's outline is drawn at its own rect");

    for edge: edges {
        for drawn + 1..ui.draw.cmds.count - 1 {
            c := ui.draw.cmds[it];

            if c.kind == .RECT && c.color.a > 0 && edge.x >= c.rect.x && edge.x <= c.rect.x + c.rect.w && edge.y >= c.rect.y && edge.y <= c.rect.y + c.rect.h {
                expect(false, "nothing is painted over the panel's outline");
            }
        }
    }
}

a_file_in_the_editor_has_an_outlined_panel :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha\nbeta\n");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);
    frame(*ui);

    expect_outlined_panel(*ui, panel_around(find_role(*ui, .TEXT_EDITOR)));
} @test

an_empty_editor_has_an_outlined_panel :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha\n");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    frame(*ui);

    expect_outlined_panel(*ui, panel_around(find_label(*ui, "No file open")));
} @test

each_editor_group_has_an_outlined_panel :: (t: *Test) {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "alpha\n");
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    mounted(*ui, *ed, root);
    click(*ui, find_label(*ui, "file a.txt"));
    frame(*ui);
    split_editor(*ed);
    frame(*ui);
    frame(*ui);

    first := panel_around(find_role(*ui, .TEXT_EDITOR, 0));
    second := panel_around(find_role(*ui, .TEXT_EDITOR, 1));

    expect(first != second, "each group is its own panel");
    expect_outlined_panel(*ui, first);
    expect_outlined_panel(*ui, second);
} @test
