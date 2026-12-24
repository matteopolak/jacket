#import "Basic";
#import "String";
#import "File";
#import "Extensions/Testing";
#import "Extensions/UI";
#import "Extensions/Json";

// An editor on a folder with `a.txt` open.
faults_editor :: (t: *Test, ui: *UI_State, ed: *Editor) -> root: string {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.txt", root), "one\n");
    write_entire_file(tprint("%/b.txt", root), "two\n");
    mounted(ui, ed, root);
    open_document(ed, tprint("%/a.txt", root));
    frame(ui);

    return root;
}

closing_asks_again_after_the_text_changed :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    faults_editor(t, *ui, *ed);

    doc := active_document(*ed);

    insert_text(view(doc), "x");
    sync_doc(doc);
    close_active(*ed);
    expect_equal(ed.docs.count, 1);
    insert_text(view(doc), "y");
    sync_doc(doc);
    close_active(*ed);
    expect_equal(ed.docs.count, 1);
    close_active(*ed);
    expect_equal(ed.docs.count, 0);
} @test

the_save_as_prompt_asks_before_replacing_another_file :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    root := faults_editor(t, *ui, *ed);
    other := tprint("%/b.txt", root);

    set(ed.prompt_kind, Dialog_Kind.SAVE);
    set(ed.quick_open_open, true);
    set_contents(*ed.quick_open_path, "b.txt");
    submit_prompt(*ed);

    text, _ := read_entire_file(other,, temp);

    expect_equal(text, "two\n");
    expect(peek(ed.quick_open_open));
    submit_prompt(*ed);
    text, _ = read_entire_file(other,, temp);
    expect_equal(text, "one\n");
} @test

clicking_a_problem_shows_its_document :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    root := faults_editor(t, *ui, *ed);
    first := active_document(*ed);
    message := "[{\"range\":{\"start\":{\"line\":0,\"character\":1},\"end\":{\"line\":0,\"character\":2}},\"message\":\"wrong here\",\"severity\":1}]";
    parsed, _ := from_json(Json_Value, message);

    first.diagnostics = parsed;
    bump(first.diagnostics_rev);
    open_document(*ed, tprint("%/b.txt", root));
    show_panel(*ed, "problems");
    frame(*ui);
    frame(*ui);
    click(*ui, find_label(*ui, "wrong here   a.txt:1:2"));
    frame(*ui);
    expect(find_document(*ed, peek(ed.shown[0])) == first);
} @test

what_cannot_be_read_is_not_a_new_file :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    root := faults_editor(t, *ui, *ed);

    expect(open_document(*ed, root) == null);
    expect_equal(ed.docs.count, 1);
} @test

a_reloaded_file_keeps_the_caret_on_a_character :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    root := faults_editor(t, *ui, *ed);
    doc := active_document(*ed);

    move_caret(*doc.edit, 2);
    write_entire_file(tprint("%/a.txt", root), "aé\n");
    reload_document(*ed, doc);
    expect_equal(doc.edit.cursor, 1);
} @test

closing_a_group_leaves_its_documents_on_a_group_that_is_there :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    faults_editor(t, *ui, *ed);
    split_editor(*ed);
    frame(*ui);

    doc := active_document(*ed);

    close_group(*ed);
    frame(*ui);
    expect(split_has(*ed.groups, doc.side));
} @test

a_file_named_at_start_joins_a_group_of_the_saved_split :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    root := faults_editor(t, *ui, *ed);

    split_editor(*ed);
    frame(*ui);

    // Only the second group is left.
    set(ed.focus_group, 0);
    refresh_active(*ed);
    close_group(*ed);
    frame(*ui);

    groups := split_tree_save(*ed.groups,, temp);

    free(*ui);
    close_editor(*ed);

    again := headless(.{ width = 900, height = 600 });
    next: Editor;

    defer {
        free(*again);
        close_editor(*next);
    }

    next.ui = *again;
    next.root = copy_string(root);
    next.config.groups = copy_string(groups);
    push_ui(*again);
    init_state(*next);
    pop_ui();
    open_document(*next, tprint("%/a.txt", root));
    mount(*again, *next, build);
    frame(*again);

    for 0..MAX_GROUPS - 1 {
        if in_group(next.docs[0], it) expect(split_has(*next.groups, it));
    }
} @test

// What the terminal's screen says, its rows run together as a wrapped line is.
terminal_screen :: (ed: *Editor) -> string {
    text := "";

    for 0..ed.terminal.grid.rows - 1 text = tprint("%1%2", text, Term.row_text(*ed.terminal.grid, it,, temp));

    return text;
}

frames_of_terminal :: (ui: *UI_State) {
    for 1..60 {
        ui.now += 0.1;
        frame(ui);
        sleep_milliseconds(10);
    }
}

showing_the_terminal_again_types_nothing_into_it :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    faults_editor(t, *ui, *ed);
    toggle_terminal(*ed);
    frames_of_terminal(*ui);
    toggle_terminal(*ed);
    frame(*ui);
    toggle_terminal(*ed);
    frames_of_terminal(*ui);
    expect(!contains(terminal_screen(*ed), "cd '"));
} @test

shortcuts_leave_the_terminal_its_control_keys :: (t: *Test) {
    #if OS != .MACOS {
        ui := headless(.{ width = 900, height = 600 });
        ed: Editor;

        defer {
            free(*ui);
            close_editor(*ed);
        }

        faults_editor(t, *ui, *ed);
        toggle_terminal(*ed);
        frames_of_terminal(*ui);
        click(*ui, find_label(*ui, "terminal"));
        frame(*ui);
        send_key(*ui, cast(Key_Code) #char "W", .{ ctrl = true });
        frame(*ui);
        expect_equal(ed.docs.count, 1);
    }
} @test
