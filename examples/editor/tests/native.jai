#import "Basic";
#import "Extensions/Testing";
#load "../editor.jai";

menu_model_has_unique_commands_and_shortcuts :: (t: *Test) {
    expect(valid_menu(editor_menus));
    expect_equal(editor_menus.count, 13);
    expect_equal(editor_menus[0].menu, "File");
    expect_equal(editor_menus[5].menu, "Edit");
    expect_equal(editor_menus[11].menu, "View");
} @test

// An editor with its state in `ui` and no widgets: what the dialog and Save As code needs.
state_only :: (ui: *UI_State, ed: *Editor) {
    ed.ui = ui;
    push_ui(ui);
    init_state(ed);
    pop_ui();
}

cancel_does_not_open_fallback :: (t: *Test) {
    ui := headless();
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    state_only(*ui, *ed);
    set(ed.quick_open_open, true);
    apply_dialog_result(*ed, .SAVE, .{ status = .CANCELLED });
    expect(!peek(ed.quick_open_open));
    expect_equal(ed.docs.count, 0);
} @test

unsupported_and_failed_dialogs_use_the_right_prompt :: (t: *Test) {
    ui := headless();
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    state_only(*ui, *ed);
    apply_dialog_result(*ed, .SAVE, .{ status = .UNSUPPORTED });
    expect(peek(ed.quick_open_open) && peek(ed.prompt_kind) == .SAVE);
    apply_dialog_result(*ed, .FOLDER, .{ status = .FAILED });
    expect(peek(ed.quick_open_open) && peek(ed.prompt_kind) == .FOLDER);
} @test

save_as_only_changes_identity_after_success :: (t: *Test) {
    // Documents keep canonical paths, and the temporary folder may sit behind a symlink.
    root, root_ok := get_absolute_path(temp_dir(t));

    defer free(root);
    expect(root_ok);
    original := tprint("%/original.txt", root);
    renamed := tprint("%/renamed.txt", root);

    write_entire_file(original, "original");
    ui := headless();
    ed: Editor;

    state_only(*ui, *ed);
    ed.root = copy_string(root);

    defer {
        free(*ui);
        close_editor(*ed);
    }

    doc := open_document(*ed, original);

    set_contents(*doc.edit, "changed");
    expect(!save_document_as(*ed, tprint("%/missing/fail.txt", root)));
    expect_equal(doc.path, original);
    expect(is_dirty(doc));
    expect(save_document_as(*ed, renamed));
    expect_equal(doc.path, renamed);
    expect_equal(doc.name, "renamed.txt");
    expect(!is_dirty(doc));
    text, ok := read_entire_file(renamed);

    defer free(text);
    expect(ok);
    expect_equal(text, "changed");
    old, old_ok := read_entire_file(original);

    defer free(old);
    expect(old_ok);
    expect_equal(old, "original");
} @test

// An editor on a file of its own, with that file open and changed in the editor.
changed_file :: (t: *Test, ui: *UI_State, ed: *Editor) -> string {
    path := tprint("%/note.txt", temp_dir(t));

    expect(write_entire_file(path, "one\n"));
    state_only(ui, ed);
    doc := open_document(ed, path);

    insert_text(*doc.edit, "mine ");
    sync_doc(doc);

    return path;
}

closing_with_unsaved_changes_asks_first :: (t: *Test) {
    ui := headless();
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    path := changed_file(t, *ui, *ed);

    expect(!may_close_window(*ed));
    expect_equal(peek(ed.question), Question.CLOSE_UNSAVED);
    expect(!ui.quit);

    save_all_and_close(*ed);
    expect_equal(file_text(path), "mine one\n");
    expect(ui.quit);
    expect(may_close_window(*ed));
} @test

discarding_closes_and_leaves_the_file :: (t: *Test) {
    ui := headless();
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    path := changed_file(t, *ui, *ed);

    discard_and_close(*ed);
    expect_equal(file_text(path), "one\n");
    expect(ui.quit);
} @test

saving_over_an_outside_change_asks_first :: (t: *Test) {
    ui := headless();
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    path := changed_file(t, *ui, *ed);

    expect(write_entire_file(path, "theirs\n"));

    expect(!save_document(*ed));
    expect_equal(peek(ed.question), Question.SAVE_OVER);
    expect_equal(file_text(path), "theirs\n");

    // Saving everything on the way out asks too.
    save_all_and_close(*ed);
    expect_equal(peek(ed.question), Question.SAVE_OVER);
    expect(!ui.quit);

    answer_save_over(*ed, true);
    expect_equal(file_text(path), "mine one\n");

    // What was written is what the file is expected to hold.
    insert_text(*active_document(*ed).edit, "again ");
    expect(save_document(*ed));
} @test

reloading_takes_the_text_on_disk :: (t: *Test) {
    ui := headless();
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    path := changed_file(t, *ui, *ed);

    expect(write_entire_file(path, "theirs\n"));
    expect(!save_document(*ed));

    answer_save_over(*ed, false);
    expect_equal(contents(*active_document(*ed).edit), "theirs\n");
    expect(!is_dirty(active_document(*ed)));
    expect_equal(file_text(path), "theirs\n");
} @test
