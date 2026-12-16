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
