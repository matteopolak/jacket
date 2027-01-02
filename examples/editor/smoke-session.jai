// A scripted editing session against the editor with no window: the file tree, opening, typing,
// saving, undo, search, tabs, the clipboard and the configuration, then one frame drawn on the GPU
// with system fonts. Run it with `just ui-editor-smoke` (or
// `jaic examples/editor/smoke.jai -interp`). It exits non-zero on the first failed check.

#import "String";
Files :: #import "Extensions/File";
#import "Extensions/Font";
#load "editor.jai";

failures := 0;

check :: (ok: bool, what: string) {
    if ok {
        print("ok    %\n", what);
    } else {
        print("FAIL  %\n", what);
        failures += 1;
    }
}

clipboard_text: string;

clipboard_get :: () -> string {
    return clipboard_text;
}

clipboard_set :: (text: string) {
    free(clipboard_text.data);
    clipboard_text = copy_string(text);
}

both_modifiers :: Modifiers.{ ctrl = true, super = true };

// Run one frame. The UI's clock moves a tenth of a second per frame, so its timers (the poll of
// the watcher and the language server, the caret blink) come due without waiting for real time.
step :: (ui: *UI_State) {
    ui.now += 0.1;
    frame(ui);
}

press :: (ui: *UI_State, key: Key_Code, mods: Modifiers = .{}) {
    send_key(ui, key, mods);
    step(ui);
}

type :: (ui: *UI_State, text: string) {
    send_text(ui, text);
    step(ui);
}

shortcut :: (ui: *UI_State, letter: u8) {
    press(ui, cast(Key_Code) letter, both_modifiers);
}

read_text :: (path: string) -> string {
    text, ok := read_entire_file(path);
    if !ok return "";
    return text;
}

// A completion list with several kinds of item, as a server would send it: signatures, documentation and sort text.
SMOKE_COMPLETIONS :: #string END
[
 {"label":"request_path","kind":3,"detail":"(ed: *Editor, ui: *UI_State, kind: Dialog_Kind)","sortText":"1","documentation":{"kind":"markdown","value":"Opens the path prompt for `kind`.\n\n- `.OPEN` picks a file\n- `.SAVE` names a new one\n\n```jai\nrequest_path(ed, ui, .SAVE);\n```"}},
 {"label":"request_close","kind":3,"detail":"(ed: *Editor)","sortText":"2"},
 {"label":"requested","kind":6,"detail":"bool","sortText":"3"},
 {"label":"request_line","kind":5,"detail":"int","sortText":"4"},
 {"label":"Request_State","kind":22,"detail":"struct","sortText":"5"},
 {"label":"Request_Kind","kind":13,"detail":"enum","sortText":"6"},
 {"label":"REQUEST_FAILED","kind":20,"detail":"Request_Kind = 2","sortText":"7"},
 {"label":"REQUEST_LIMIT","kind":21,"detail":"int","sortText":"8"},
 {"label":"Requests","kind":9,"detail":"Extensions/Http","sortText":"9"},
 {"label":"requires","kind":14,"sortText":"a"},
 {"label":"request_snippet","kind":15,"detail":"for ... { }","sortText":"b"},
 {"label":"Request_T","kind":25,"sortText":"c"},
 {"label":"request.jai","kind":17,"sortText":"d"}
]
END

// Put the editor in a state worth a picture: `palette`, `tree-menu`, `tab-menu`, `text-menu`, `file-menu`, `find`, `hover`, `completion`, `rename`, `mouse-hover`, `mouse-hover-text`, `split`, `splits`, `edge-drop`, `terminal`, `new-file`, `new-folder`, `new-file-error`, `tree-rename` or `empty-new-file`.
show_state :: (ui: *UI_State, ed: *Editor, state: string) {
    if state == "no-file" || state == "no-file-hover" {
        close_active(ed);
        for 1..4 step(ui);

        if state == "no-file-hover" {
            row := find_label(ui, "Open Folder…");

            send_mouse_move(ui, row.rect.x + 40, row.rect.y + row.rect.h / 2);
            for 1..6 step(ui);
        }
    } else if state == "palette" {
        open_palette(ed);
        step(ui);

        for 1..14 send_key(ui, .ARROW_DOWN);
    } else if state == "tree-menu" {
        row := find_label(ui, "file ui.jai");

        if !row row = find_role(ui, .LIST_ITEM, 3);

        send_mouse_move(ui, row.rect.x + 60, row.rect.y + row.rect.h / 2);
        step(ui);
        set_target(ed, ed.root, true);
        open_tree_menu(ed);
    } else if state == "tab-menu" {
        send_mouse_move(ui, 330, 70);
        step(ui);
        open_tab_menu(ed);
    } else if state == "text-menu" {
        send_mouse_move(ui, 600, 300);
        step(ui);
        open_text_menu(ed);
    } else if state == "file-menu" {
        click(ui, find_label(ui, "File"));
    } else if state == "find" {
        set(ed.search_open, true);
        step(ui);
        set_search_query(ed, "request");
        step(ui);
    } else if state == "split" {
        open_document(ed, tprint("%/ui.jai", ed.root));
        open_document(ed, tprint("%/editor.jai", ed.root));
        split_editor(ed);
        for 1..4 step(ui);

        // Each side keeps its own caret in the one text, and what is typed on the right shows on the left.
        doc := active_document(ed);

        move_caret(view_in(doc, 0), 0);
        move_caret(view_in(doc, 1), find_index_from_left(contents(*doc.edit), "open_document"));
        insert_text(view_in(doc, 1), "x");
        sync_doc(doc);
        for 1..3 step(ui);
    } else if state == "splits" {
        for name: string.["ui.jai", "editor.jai", "language.jai", "hover.jai"] open_document(ed, tprint("%/%", ed.root, name));

        // The first group takes two thirds; the rest is a column of the second group over a row of two.
        shape := "{\"axis\":\"horizontal\",\"ratio\":0.6667,\"first\":{\"leaf\":0},\"second\":{\"axis\":\"vertical\",\"ratio\":0.5,\"first\":{\"leaf\":1},\"second\":{\"axis\":\"horizontal\",\"ratio\":0.5,\"first\":{\"leaf\":2},\"second\":{\"leaf\":3}}}}";

        check(split_tree_load(*ed.groups, shape, MAX_GROUPS) == "", "the editor takes a nested split shape");

        for 1..3 move_tab(ed, ed.docs[it], 0, it);

        set(ed.focus_group, 0);
        refresh_active(ed);
        for 1..4 step(ui);
    } else if state == "edge-drop" {
        for name: string.["ui.jai", "editor.jai", "language.jai"] open_document(ed, tprint("%/%", ed.root, name));
        for 1..4 step(ui);

        // A tab held over the right edge of the text: the half it would take is marked.
        grabbed := find_role(ui, .TAB, 2);
        text := find_role(ui, .TEXT_EDITOR, 0);

        send_mouse_move(ui, grabbed.rect.x + 12, grabbed.rect.y + grabbed.rect.h / 2);
        send_mouse_down(ui);
        step(ui);
        send_mouse_move(ui, text.rect.x + text.rect.w * 0.9, text.rect.y + text.rect.h / 2);
        for 1..4 step(ui);
    } else if state == "tab-drag" {
        open_document(ed, tprint("%/ui.jai", ed.root));
        open_document(ed, tprint("%/editor.jai", ed.root));
        split_editor(ed);
        open_document(ed, tprint("%/language.jai", ed.root));
        for 1..4 step(ui);

        // A tab from the left strip is held over the tab of the right one.
        grabbed := find_role(ui, .TAB, 1);
        target := find_role(ui, .TAB, 3);

        send_mouse_move(ui, grabbed.rect.x + 12, grabbed.rect.y + grabbed.rect.h / 2);
        send_mouse_down(ui);
        step(ui);
        send_mouse_move(ui, target.rect.x + 6, target.rect.y + target.rect.h / 2);

        for 1..4 step(ui);
    } else if state == "mouse-hover" {
        doc := active_document(ed);
        text := contents(*doc.edit);
        at := find_index_from_left(text, "request_path");
        pos := Lsp.position(text, at);

        doc.diagnostics, _ = from_json(Json_Value, tprint("[{\"range\":{\"start\":{\"line\":%,\"character\":%},\"end\":{\"line\":%,\"character\":%}},\"severity\":1,\"message\":\"request_path is declared twice\"},{\"range\":{\"start\":{\"line\":%,\"character\":%},\"end\":{\"line\":%,\"character\":%}},\"severity\":2,\"message\":\"unused procedure: request_path is never called, so it is not compiled into the program. Remove it, or call it from a procedure that is reachable from main, or mark it with @Used if a plugin calls it by name at compile time\"}]", pos.line, pos.character, pos.line, pos.character + 12, pos.line, pos.character, pos.line, pos.character + 12));
        bump(doc.diagnostics_rev);

        for 1..3 step(ui);

        word := text_range_rect(ui, find_role(ui, .TEXT_EDITOR), at, at + 12);

        send_mouse_move(ui, word.x + word.w / 2, word.y + word.h / 2);

        for 1..8 step(ui);
    } else if state == "mouse-hover-text" {
        doc := active_document(ed);
        text := contents(*doc.edit);
        at := find_index_from_left(text, "dock_central");

        for 1..3 step(ui);

        word := text_range_rect(ui, find_role(ui, .TEXT_EDITOR), at, at + 12);

        send_mouse_move(ui, word.x + word.w / 2, word.y + word.h / 2);

        for 1..8 step(ui);

        // What the server answers for a procedure, as it writes it.
        hover := *ed.mouse_hover;

        hover.text = copy_string("```jai\nrequest_path :: (\n    ed: *Editor,\n    ui: *UI_State,\n    kind: Dialog_Kind,\n) -> bool\n```\n\nAsks for a path in a dialog of `kind`. The answer goes to `ed`, which opens it when the user confirms.\n\n- ed: the editor that asks.\n- kind: what the dialog is for.\n\n---\n\n*expands to*\n\n```jai\nopen_dialog(ed, kind);\n```");
        open_hover_popup(ed, doc);

        for 1..8 step(ui);
    } else if state == "rename" {
        doc := active_document(ed);

        move_caret(*doc.edit, find_index_from_left(contents(*doc.edit), "request_path") + 4);
        sync_doc(doc);

        for 1..3 step(ui);

        set_contents(*ed.rename_field, "request_path");
        ed.rename_open = true;
        bump(ed.popup_rev);
    } else if state == "hover" || state == "completion" {
        doc := active_document(ed);

        move_caret(*doc.edit, find_index_from_left(contents(*doc.edit), "request_path") + 4);
        sync_doc(doc);

        for 1..6 step(ui);

        if state == "hover" {
            ed.hover = copy_string("request_path :: (ed: *Editor, ui: *UI_State, kind: Dialog_Kind)");
            ed.hover_doc = doc;
            ed.hover_cursor = doc.edit.cursor;
            ed.hover_version = doc.edit.buffer.version;
        } else {
            items, _ := from_json(Json_Value, SMOKE_COMPLETIONS);

            defer free_json(*items);
            adopt_completion(ed, doc, *items, false, contents(*doc.edit), doc.edit.cursor, doc.edit.cursor - 4);
        }

        bump(ed.popup_rev);
    } else if state == "debug" {
        check(stop_at_the_print(ui, ed), "the picture's program stops at its print");
        for 1..4 step(ui);
    } else if state == "terminal" {
        show_terminal(ed, ed.root);

        for 1..60 {
            step(ui);
            sleep_milliseconds(15);
        }

        Term.send_input(*ed.terminal, "ls\r");

        for 1..40 {
            step(ui);
            sleep_milliseconds(15);
        }
    } else if state == "new-file" || state == "new-folder" || state == "new-file-error" {
        // A name typed in a folder of the tree: the project's `tools` folder when it has one. The error is a name that is taken.
        folder := tprint("%/tools", ed.root);

        if !Files.is_directory(folder) || state == "new-file-error" folder = ed.root;

        set_target(ed, folder, true);
        begin_new_entry(ed, state == "new-folder");
        for 1..4 step(ui);

        if state == "new-file-error" {
            type(ui, "ui.jai");
            press(ui, .ENTER);
        } else type(ui, ifx state == "new-folder" then "assets" else "main_test.jai");
    } else if state == "tree-rename" {
        set_target(ed, tprint("%/hover.jai", ed.root), false);
        begin_rename(ed);
    } else if state == "empty-new-file" {
        close_active(ed);
        for 1..4 step(ui);
        click(ui, find_label(ui, "New File"));
    }

    for 1..6 step(ui);
}

// A name for a new file or folder, or for a rename, is typed in a row of the file tree.
check_name_entries :: (ed: *Editor, ui: *UI_State, root: string) {
    open_before := ed.docs.count;
    sub := tprint("%/sub", root);

    check(!Files.failed(Files.make_dir(sub)), "a folder for the name entries");
    write_entire_file(tprint("%/sub/inner.jai", root), "x :: 1;\n");
    set_target(ed, root, true);
    begin_new_entry(ed, false);
    for 1..3 step(ui);

    field := find_role(ui, .TEXT_FIELD);

    check(field != null && ui.focus == field, "New File puts a focused field in the tree");
    check(find_label(ui, "New file in") == null && !peek(ed.quick_open_open), "New File shows no prompt bar");
    check(field != null && field.rect.y > find_label(ui, "file notes.txt").rect.y, "a new entry's row is at the bottom of the project folder");
    check(field != null && field.rect.w < 260 && field.rect.h < 40, "the field is compact");

    type(ui, "made.txt");
    press(ui, .ENTER);
    for 1..3 step(ui);

    check(file_exists(tprint("%/made.txt", root)), "Enter creates the file");
    check(ed.entry_mode == .NONE && find_role(ui, .TEXT_FIELD) == null, "the field leaves the tree");
    check(ed.docs.count == open_before + 1 && ends_with(active_document(ed).path, "made.txt"), "the new file opens");
    check(find_label(ui, "file made.txt") != null, "the new file is in the tree");

    // Escape and a click elsewhere leave without creating anything.
    begin_new_entry(ed, false);
    for 1..3 step(ui);

    type(ui, "never.txt");
    press(ui, .ESCAPE);
    for 1..3 step(ui);

    check(ed.entry_mode == .NONE && find_role(ui, .TEXT_FIELD) == null && !file_exists(tprint("%/never.txt", root)), "Escape leaves the name");

    begin_new_entry(ed, false);
    for 1..3 step(ui);

    type(ui, "never.txt");
    click(ui, find_label(ui, "file notes.txt"));
    for 1..3 step(ui);

    check(ed.entry_mode == .NONE && find_role(ui, .TEXT_FIELD) == null && !file_exists(tprint("%/never.txt", root)), "a click elsewhere leaves the name");

    // A name that cannot be used stays in the row, with the reason under it in the error colour.
    begin_new_entry(ed, false);
    for 1..3 step(ui);

    type(ui, "notes.txt");
    press(ui, .ENTER);
    for 1..3 step(ui);

    message := find_label(ui, "notes.txt already exists");

    field = find_role(ui, .TEXT_FIELD);

    check(message != null && field != null && message.rect.y >= field.rect.y + field.rect.h - 1, "an existing name shows its error under the field");
    check(message != null && message.text_style.color == ui.theme_cell.value.error, "the error is in the error colour");
    check(ed.entry_mode == .NEW_FILE && ui.focus == field, "the field stays open to fix the name");

    for 1..9 press(ui, .BACKSPACE);

    type(ui, "a/b");
    press(ui, .ENTER);
    for 1..3 step(ui);

    check(find_label(ui, "A name cannot be empty or hold a slash") != null, "a name with a slash is refused");
    press(ui, .ESCAPE);
    for 1..3 step(ui);

    // A folder: the row is in the folder, opened, at the bottom of what it holds.
    set_target(ed, sub, true);
    begin_new_entry(ed, true);
    for 1..3 step(ui);

    field = find_role(ui, .TEXT_FIELD);
    folder_row := find_label(ui, "folder sub");

    check(field != null && find_label(ui, "file inner.jai") != null, "the folder opens for the new entry");
    check(field != null && field.rect.y > find_label(ui, "file inner.jai").rect.y && field.rect.y < find_label(ui, "file hello.jai").rect.y, "the row is the last of the folder's");
    check(field != null && field.rect.x > folder_row.rect.x + 10, "the row is indented into the folder");
    type(ui, "deep");
    press(ui, .ENTER);
    for 1..3 step(ui);

    check(Files.is_directory(tprint("%/sub/deep", root)), "Enter creates the folder");
    check(find_label(ui, "folder deep") != null, "the new folder is in the tree");

    // Rename edits the name in place; a file's name is selected up to its extension.
    renamed_from := tprint("%/made.txt", root);

    set_target(ed, renamed_from, false);
    begin_rename(ed);
    for 1..3 step(ui);

    field = find_role(ui, .TEXT_FIELD);
    check(field != null && contents(*ed.entry_name) == "made.txt" && selected_text(*ed.entry_name) == "made", "Rename selects the name up to the extension");
    check(find_label(ui, "file made.txt") == null, "the renamed row is the field");
    type(ui, "kept");
    press(ui, .ENTER);
    for 1..3 step(ui);

    check(!file_exists(renamed_from) && file_exists(tprint("%/kept.txt", root)), "Enter renames the file");
    check(find_label(ui, "file kept.txt") != null && find_role(ui, .TEXT_FIELD) == null, "the tree shows the new name");

    set_target(ed, tprint("%/kept.txt", root), false);
    begin_rename(ed);
    for 1..3 step(ui);

    press(ui, .ESCAPE);
    for 1..3 step(ui);

    check(file_exists(tprint("%/kept.txt", root)) && find_label(ui, "file kept.txt") != null, "Escape keeps the old name");

    // From a menu: the field keeps the focus after the menu has closed.
    set_target(ed, root, true);
    open_tree_menu(ed);
    for 1..3 step(ui);

    click(ui, find_label(ui, "New Folder…"));
    for 1..4 step(ui);

    field = find_role(ui, .TEXT_FIELD);
    check(ed.entry_mode == .NEW_FOLDER && field != null && ui.focus == field, "New Folder from the tree menu keeps a focused field");
    press(ui, .ESCAPE);
    for 1..3 step(ui);

    open_palette(ed);
    for 1..3 step(ui);

    type(ui, "New File");
    press(ui, .ENTER);
    for 1..4 step(ui);

    field = find_role(ui, .TEXT_FIELD);
    check(ed.entry_mode == .NEW_FILE && field != null && ui.focus == field, "New File from the palette keeps a focused field");
    press(ui, .ESCAPE);
    for 1..3 step(ui);

    check(ed.entry_mode == .NONE, "Escape leaves the palette's new file");

    // A row far out of view is scrolled to.
    wide := tprint("%/wide", root);

    check(!Files.failed(Files.make_dir(wide)), "a folder with many files");
    for 0..119 write_entire_file(tprint("%/f%.txt", wide, it + 1000), "");

    mark_tree_dirty(ed);
    set_target(ed, wide, true);
    toggle_directory(ed, wide);
    for 1..3 step(ui);

    scroll_content(ed.tree_list, 0, -100000);
    for 1..3 step(ui);

    check(find_label(ui, "file f1119.txt") == null, "the tree is scrolled away from the folder's last row");
    begin_new_entry(ed, false);
    for 1..6 step(ui);

    field = find_role(ui, .TEXT_FIELD);
    check(field != null && field.rect.y >= ed.tree_list.rect.y && field.rect.y + field.rect.h <= ed.tree_list.rect.y + ed.tree_list.rect.h, "a new entry's row scrolls into view");
    press(ui, .ESCAPE);
    for 1..3 step(ui);

    for 1..ed.docs.count - open_before close_active(ed);
}

run_smoke :: (gpu_frame: bool = false) {
    base := Files.temp_root();

    root := tprint("%/jacket-editor-smoke-%", base, to_milliseconds(current_time_monotonic()));

    make_directory_if_it_does_not_exist(root);

    hello := tprint("%/hello.jai", root);
    notes := tprint("%/notes.txt", root);
    config := tprint("%/config.json", root);

    write_entire_file(hello, "main :: () {\n    print(\"hi\");\n}\n");
    write_entire_file(notes, "alpha beta\nalpha 42\nbeta 7\n");

    ed: Editor;
    ui := headless(.{ width = 900, height = 600 });
    ui.hooks.clipboard_get = clipboard_get;
    ui.hooks.clipboard_set = clipboard_set;

    open_editor(*ed, *ui, root);
    if !ed.language.running check(Str.contains(peek(ed.status), "not found"), "missing server leaves an editor status message");

    free(ed.config_file.data);
    ed.config_file = copy_string(config);
    mount(*ui, *ed, build);

    step(*ui);
    step(*ui);

    // The tree lists the folder, and clicking an entry opens it in a tab.
    check(find_label(*ui, "file hello.jai") != null, "tree lists hello.jai");
    check(find_label(*ui, "file notes.txt") != null, "tree lists notes.txt");
    check(find_label(*ui, "No file open") != null, "empty state before opening");

    click(*ui, find_label(*ui, "file hello.jai"));
    step(*ui);
    check(ed.docs.count == 1, "click opens a tab");
    check(find_label(*ui, "hello.jai") != null, "tab is titled hello.jai");

    // Type into the editor, then save.
    click(*ui, find_role(*ui, .TEXT_EDITOR));
    step(*ui);
    press(*ui, .HOME, .{ ctrl = true, super = true });
    type(*ui, "// header");
    press(*ui, .ENTER);
    doc := active_document(*ed);

    check(is_dirty(doc), "typing marks the document modified");
    check(begins_with(contents(*doc.edit), "// header\nmain"), "typed text reached the buffer");

    shortcut(*ui, #char "S");
    check(!is_dirty(doc), "Cmd+S clears the modified flag");
    saved_file := read_text(hello);

    defer free(saved_file);
    check(begins_with(saved_file, "// header\nmain"), "Cmd+S wrote the file");

    // IME preedit is transient; only the committed text enters the buffer and undo history.
    saved := copy_string(contents(*doc.edit));

    send_composition(*ui, "か");
    step(*ui);
    check(doc.edit.composing && doc.edit.composition == "か", "marked text reaches the editor");
    check(!is_dirty(doc) && contents(*doc.edit) == saved, "preedit leaves saved contents unchanged");
    send_composition(*ui, "かな");
    step(*ui);
    check(doc.edit.composition == "かな", "marked text updates across frames");
    send_composition(*ui, "仮名", commit = true);
    step(*ui);
    check(!doc.edit.composing && is_dirty(doc), "IME commit modifies the document");
    check(undo_edit(*doc.edit) && contents(*doc.edit) == saved, "one undo removes the complete IME commit");
    sync_doc(doc);
    send_composition(*ui, "discard");
    step(*ui);
    send_composition(*ui, "", cancel = true);
    step(*ui);
    check(!doc.edit.composing && contents(*doc.edit) == saved, "cancel discards marked text");
    free(saved.data);

    // Undo and redo.
    shortcut(*ui, #char "Z");
    check(is_dirty(doc), "undo makes the saved text stale");
    after_undo := read_text(hello);

    defer free(after_undo);
    check(contents(*doc.edit) != after_undo, "undo changed the text");
    press(*ui, cast(Key_Code) #char "Z", .{ ctrl = true, super = true, shift = true });

    // Clipboard: select all, copy, then paste at the end.
    shortcut(*ui, #char "A");
    shortcut(*ui, #char "C");
    check(begins_with(clipboard_text, "// header"), "copy fills the clipboard");
    press(*ui, .END, .{ ctrl = true, super = true });
    shortcut(*ui, #char "V");
    check(doc.edit.buffer.length > clipboard_text.count, "paste inserts the clipboard text");

    // A second document, a tab switch and the unsaved-changes guard on close.
    open_document(*ed, "notes.txt");
    step(*ui);
    step(*ui);
    check(ed.docs.count == 2 && peek(ed.active) == 1, "second tab opens and is active");

    // Search: plain text, then a regex.
    shortcut(*ui, #char "F");
    step(*ui);
    click(*ui, find_role(*ui, .TEXT_FIELD));
    step(*ui);
    type(*ui, "alpha");
    step(*ui);
    check(ed.search_marks.count == 2, "plain search finds two matches");

    set(ed.search_regex, true);
    set_search_query(*ed, "[0-9]+");
    step(*ui);
    check(ed.search_marks.count == 2, "regex search finds the two numbers");
    check(find_label(*ui, "2 matches") != null, "the match count is shown");

    set_search_query(*ed, "(");
    step(*ui);
    check(ed.search_error.count > 0, "invalid regex reports an error");
    set(ed.search_open, false);
    step(*ui);
    check(find_role(*ui, .TEXT_FIELD) == null && ed.search_marks.count == 0, "closing the search bar clears the marks");

    // Closing the modified first tab needs a second request.
    show_document(*ed, 0);
    close_active(*ed);
    check(ed.docs.count == 2, "closing a modified tab asks first");
    close_active(*ed);
    check(ed.docs.count == 1, "the second request closes it");

    // Files appear on disk and the tree picks them up.
    write_entire_file(tprint("%/later.jai", root), "x :: 1;\n");
    mark_tree_dirty(*ed);
    step(*ui);
    check(find_label(*ui, "file later.jai") != null, "new file shows in the tree");

    check_name_entries(*ed, *ui, root);

    // The configuration survives a round trip.
    ed.config.font_size = 17;
    ed.config.tab_width = 2;
    ed.config.ui_zoom = 1.25;
    save_config(ed.config, config);
    loaded := load_config(config);

    check(loaded.font_size == 17 && loaded.tab_width == 2 && loaded.ui_zoom == 1.25, "config round trips through JSON");
    check(load_config(tprint("%/missing.json", root)).ui_zoom == 1, "a config without a zoom is the normal size");
    check(load_config(tprint("%/missing.json", root)).tab_width == 4, "a missing config gives the defaults");

    // Native menu models and their routing are tested without opening a menu or dialog.
    check(valid_menu(editor_menus), "native menu model has unique IDs and shortcuts");
    before := ed.config.line_numbers;

    send_menu_action(*ui, editor_menus, 13);
    step(*ui);
    check(ed.config.line_numbers != before, "View menu action follows the shortcut path once");
    apply_dialog_result(*ed, .SAVE, .{ status = .CANCELLED });
    step(*ui);
    check(!peek(ed.quick_open_open) && find_label(*ui, "Save as (absolute, or relative to the folder)") == null, "cancelled dialog does not open the fallback");
    apply_dialog_result(*ed, .SAVE, .{ status = .UNSUPPORTED });
    step(*ui);
    check(peek(ed.quick_open_open) && peek(ed.prompt_kind) == .SAVE, "unsupported save dialog opens Save As prompt");
    check(find_label(*ui, "Save as (absolute, or relative to the folder)") != null, "the Save As prompt is on screen");
    press(*ui, .ESCAPE);
    check(!peek(ed.quick_open_open), "Escape closes the prompt");
    renamed := tprint("%/renamed.txt", root);

    check(save_document_as(*ed, renamed), "Save As writes a new path");
    check(active_document(*ed).path == renamed && file_exists(renamed), "Save As updates the tab identity");

    if gpu_frame {
        // One frame on the GPU with real fonts: the picture must contain more than the background.
        // EDITOR_SMOKE_SCALE picks the device pixels per point, such as 2 for a Retina display.
        shown_scale := 1.0;
        scale_text := environment_variable("EDITOR_SMOKE_SCALE");

        if scale_text.count {
            parsed, parsed_ok := string_to_float64(scale_text);
            if parsed_ok shown_scale = cast(float) parsed;
        }

        gpu := headless(.{ width = 1400, height = 900, scale = shown_scale, system_fonts = true });
        shown: Editor;

        // EDITOR_SMOKE_OPEN names a file to show instead of the sample, and EDITOR_SMOKE_SHOT where to keep the picture.
        shown_file := environment_variable("EDITOR_SMOKE_OPEN");
        shown_root := root;

        if shown_file.count {
            shown_file = absolute_path(shown_file);
            shown_root = parent_directory(shown_file);
        } else shown_file = hello;

        // EDITOR_SMOKE_LANGUAGE=1 starts jailsp for the picture, so it shows the semantic colours.
        with_language := environment_variable("EDITOR_SMOKE_LANGUAGE") == "1";

        open_editor(*shown, *gpu, shown_root, shown_file, language = with_language);

        // The picture's session must not write the user's settings.
        free(shown.config_file.data);
        shown.config_file = "";

        // EDITOR_SMOKE_THEME names the bundled theme to draw it in, such as "catppuccin-mocha".
        picture_theme := environment_variable("EDITOR_SMOKE_THEME");
        if picture_theme.count check(choose_theme(*shown, picture_theme), "the picture's theme is a bundled theme");

        mount(*gpu, *shown, build);

        // A few frames: the widgets that appear with a document are built by the frame after it opens.
        for 1..4 step(*gpu);

        if with_language && shown.language.running {
            for 0..1499 {
                step(*gpu);

                shown_doc := active_document(*shown);
                if (shown_doc && shown_doc.tokens.count) || shown.language.failed break;

                sleep_milliseconds(10);
            }

            for 1..4 step(*gpu);
        }

        show_state(*gpu, *shown, environment_variable("EDITOR_SMOKE_STATE"));

        shot := tprint("%/frame.png", root);

        if write_screenshot(*gpu, shot) {
            bytes, ok := read_entire_file(shot);
            check(ok && bytes.count > 4000, "GPU frame rendered to a PNG");

            keep := environment_variable("EDITOR_SMOKE_SHOT");
            if ok && keep.count write_entire_file(keep, bytes);
        } else {
            check(!missing_device("gpu", "GPU frame screenshot"), "GPU frame screenshot");
        }

        free(*gpu);
        close_editor(*shown);
    } else {
        print("skip  GPU frame (set EDITOR_SMOKE_GPU=1 to enable)\n");
    }

    // Real font metrics exercise the shared kerning/caret path without needing a GPU.
    metrics := headless();

    free(*metrics.text);

    #if OS == .MACOS {
        arial, loaded_font := load_font(*metrics.text, "/System/Library/Fonts/Supplemental/Arial.ttf");
        check(loaded_font, "proportional kerning font loads");
        set_default_font(*metrics.text, .SANS, arial);
    } else check(load_system_fonts(*metrics.text) == "", "system fonts load (set JAI_UI_FONT and JAI_UI_MONO_FONT if not)");

    style := Text_Style.{ size = 48 };
    adjustment := pair_kerning(*metrics.text, #char "A", #char "V", style);

    #if OS == .MACOS check(adjustment < 0, "AV pair has negative kerning");
    width := text_width(*metrics.text, "AV", style);

    gap := width - (glyph_advance(*metrics.text, #char "A", style) + glyph_advance(*metrics.text, #char "V", style) + adjustment);

    check(gap > -0.001 && gap < 0.001, "kerning is included in measured width");
    check(draw_text(*metrics, 0, 0, "AV", style) == width && index_at_x(*metrics.text, "AV", style, width) == 2, "kerning drawing and caret hit testing agree");
    style.font = .MONO;
    check(pair_kerning(*metrics.text, #char "A", #char "V", style) == 0, "monospace excludes pair kerning");
    free(*metrics);

    language_smoke(*ui, *ed, root);
    debugger_smoke(*ui, *ed, root);

    free(*ui);
    close_editor(*ed);
    free(clipboard_text.data);

    delete_directory_tree(root);

    if failures {
        print("\n% check(s) failed\n", failures);
        exit(1);
    }

    print("\nall checks passed\n");
}

// The program the debugger checks run.
DEBUGGED :: #string END
#import "Basic";

Point :: struct {
    x: int;
    y: int;
}

main :: () {
    point := Point.{3, 4};
    total := point.x + point.y;
    print("total %\n", total);
}
END

// Step frames until `done` answers true, for as long as a build of a small program may take.
wait_for_debugger :: (ui: *UI_State, ed: *Editor, done: (ed: *Editor) -> bool) -> bool {
    for 0..11999 {
        step(ui);

        if done(ed) return true;

        sleep_milliseconds(10);
    }

    return false;
}

stopped_with_variables :: (ed: *Editor) -> bool {
    client := *ed.debugger.client;

    if client.phase == .IDLE return true;

    return client.phase == .STOPPED && client.variables.count > 1 && client.pending.count == 0;
}

// Set a breakpoint on the first `print` of the active document, start, and open its first struct. False when
// the program did not stop.
stop_at_the_print :: (ui: *UI_State, ed: *Editor) -> bool {
    doc := active_document(ed);
    at := find_index_from_left(contents(*doc.edit), "print(");

    if at < 0 return false;

    move_caret(view(doc), at);

    line, _ := caret_position(view(doc));

    // The line above never stops, and this one does: conditions reach lldb.
    set_condition(ed, doc.path, line - 1, "point.x > 100");
    set_condition(ed, doc.path, line, "total == 7");
    start_debugging(ed);

    if !wait_for_debugger(ui, ed, stopped_with_variables) || !stopped(ed) return false;

    for variable: ed.debugger.client.variables {
        if variable.name != "point" continue;

        Dap.toggle(*ed.debugger.client, it_index);
        refresh_debugger(ed);
        break;
    }

    return wait_for_debugger(ui, ed, stopped_with_variables);
}

// A real run: `jacket debug` builds the program above and drives it with the machine's lldb-dap.
debugger_smoke :: (ui: *UI_State, ed: *Editor, root: string) {
    if environment_variable("EDITOR_REQUIRE_DEBUGGER") != "1" {
        print("skip  debugger (set EDITOR_REQUIRE_DEBUGGER=1 with `jacket` and lldb-dap installed)\n");
        return;
    }

    project := tprint("%/debugged", root);

    make_directory_if_it_does_not_exist(project);
    write_entire_file(tprint("%/main.jai", project), DEBUGGED);
    check(use_selected_path(ed, .FOLDER, project), "the debugged project opens as the folder");
    open_document(ed, tprint("%/main.jai", project));
    step(ui);

    Dap.add_watch(*ed.debugger.client, "point.x + total");

    paused := stop_at_the_print(ui, ed);
    client := *ed.debugger.client;
    output := contents(*ed.debugger.output);

    check(paused, "the debugger stops at the breakpoint");

    if !paused {
        print("%\n%\n", client.ended, output);
        return;
    }

    check(client.frames.count > 0 && ends_with(client.frames[client.frame].path, "main.jai"), "the stack starts in main.jai");

    named :: (client: *Dap.Client, name: string) -> string {
        for client.variables if it.name == name return it.value;

        return "";
    }

    check(named(client, "total") == "7", "a local has its value");
    check(!Str.contains(contents(*ed.debugger.output), "preRunCommands"), "lldb-dap's startup lines are not shown");
    check(wait_for_debugger(ui, ed, (ed: *Editor) -> bool {
        return ed.debugger.client.watches[0].value == "10";
    }), "a watch is evaluated at the stop");
    check(named(client, "y") == "4", "a struct opens into its members");

    Dap.evaluate_hover(client, "point.y");
    check(wait_for_debugger(ui, ed, (ed: *Editor) -> bool {
        return ed.debugger.client.hover.value == "4";
    }), "a name under the pointer is evaluated");

    Dap.evaluate(client, "point.x * total");
    check(wait_for_debugger(ui, ed, (ed: *Editor) -> bool {
        return Str.contains(contents(*ed.debugger.output), "21");
    }), "the console evaluates in the stopped frame");

    for client.variables if it.name == "total" {
        Dap.set_value(client, it_index, "9");
        break;
    }

    check(wait_for_debugger(ui, ed, (ed: *Editor) -> bool {
        return ed.debugger.client.watches[0].value == "12";
    }), "a variable takes a new value, and the watches read it");

    step_over(ed);
    check(wait_for_debugger(ui, ed, stopped_with_variables) && stopped(ed), "step over stops again");

    start_debugging(ed);
    check(wait_for_debugger(ui, ed, (ed: *Editor) -> bool {
        return !debugging(ed);
    }) && client.ended == "The program exited with code 0", "continue runs to the end");
    check(Str.contains(contents(*ed.debugger.output), "total 9"), "the program prints the value it was given");
}

// Live server coverage uses exactly the same frame pump and request handlers as the window.
language_smoke :: (ui: *UI_State, ed: *Editor, root: string) {
    if !ed.language.running {
        check(environment_variable("EDITOR_REQUIRE_LSP") != "1", "jailsp absent (optional language smoke skipped)");
        return;
    }

    source := "identity :: (value: int) -> int { return value; }\nmain :: () {\n    result := identity(7);\n    bad: int = \"wrong\";\n}\n";
    path := tprint("%/language.jai", root);

    write_entire_file(path, source);
    doc := open_document(ed, path);

    check(open_document(ed, tprint("%/./language.jai", root)) == doc, "canonical paths share a document and LSP URI");

    for 0..1499 {
        step(ui);
        if doc.diagnostics.items.count || ed.language.failed break;
        sleep_milliseconds(10);
    }

    check(ed.language.ready && !ed.language.failed, "jailsp initializes over stdio");
    type_errors := 0;
    for *diagnostic: doc.diagnostics.items if Lsp.number(Lsp.get(diagnostic, "severity")) == 1 type_errors += 1;

    check(type_errors > 0 && doc.diagnostic_marks.count > 0, "type error arrives as diagnostics and squiggles");

    for 0..1499 {
        step(ui);
        if doc.tokens.count || ed.language.failed break;
        sleep_milliseconds(10);
    }

    functions := 0;
    for doc.tokens if it.role == .FUNCTION functions += 1;

    check(functions >= 2, "semantic tokens arrive from jailsp as roles");
    select_range(doc, find_index_from_left(source, "identity(7)") + 2, find_index_from_left(source, "identity(7)") + 2);
    language_request(ed, "textDocument/hover");
    wait_language(ui, ed);
    check(contains(ed.hover, "identity"), "hover text arrives from jailsp");
    origin := doc.edit.cursor;

    language_request(ed, "textDocument/definition");
    wait_language(ui, ed);
    check(active_document(ed) == doc && doc.edit.cursor == 0, "definition selects the declaration");
    check(ed.back_path == doc.path && ed.back_cursor == origin, "definition records the return location");
    press(ui, .ARROW_LEFT, .{ alt = true });
    check(doc.edit.cursor == origin, "Alt+Left returns from definition");
    next := ed.language.next_id;

    language_request(ed, "textDocument/hover");
    completion_request(ed);
    asked := 0;
    for ed.language.pending if !begins_with(it.method, "textDocument/semanticTokens") asked += 1;

    check(asked == 1 && ed.language.next_id == next + 2, "new request cancels its predecessor and uses a fresh id");
    wait_language(ui, ed);
    check(ed.completion.items.items.count > 0, "completion items arrive from jailsp");
    step(ui);
    item := find_label(ui, "identity");

    check(item != null && find_role(ui, .TEXT_FIELD) == null, "the list shows the matching item and has no filter field");

    if item {
        click(ui, item);
        step(ui);
        check(contents(*doc.edit) == source && doc.edit.cursor == find_index_from_left(source, "identity(7)") + 8, "completion click replaces the whole identifier using its textEdit");
        undo_edit(*doc.edit);
        sync_doc(doc);
    }

    // Resting the mouse on a name asks the server too, without moving the caret.
    clear_language_popup(ed);
    use_at := find_index_from_left(contents(*doc.edit), "identity(7)");
    word := text_range_rect(ui, find_role(ui, .TEXT_EDITOR), use_at, use_at + 8);
    caret_before := doc.edit.cursor;

    send_mouse_move(ui, word.x + word.w / 2, word.y + word.h / 2);

    for 0..399 {
        step(ui);
        if ed.mouse_hover.text.count break;
        sleep_milliseconds(10);
    }

    check(contains(ed.mouse_hover.text, "identity") && doc.edit.cursor == caret_before, "mouse hover shows the server's text and leaves the caret");
    close_mouse_hover(ed);
    send_mouse_move(ui, 5, 5);
    step(ui);

    // Rename a symbol through the server: the prompt takes the new name and every use changes in one undo step.
    clear_language_popup(ed);
    source_text := contents(*doc.edit);

    select_range(doc, find_index_from_left(source_text, "identity(7)") + 2, find_index_from_left(source_text, "identity(7)") + 2);
    begin_symbol_rename(ed);
    wait_language(ui, ed);
    check(ed.rename_open && contents(*ed.rename_field) == "identity", "prepare rename offers the name under the caret");

    set_contents(*ed.rename_field, "same");
    submit_symbol_rename(ed);
    wait_language(ui, ed);
    after_rename := contents(*doc.edit);

    check(Str.contains(after_rename, "same :: (value") && Str.contains(after_rename, "same(7)") && !Str.contains(after_rename, "identity"), "rename changes the declaration and its use");
    check(undo_edit(*doc.edit) && Str.contains(contents(*doc.edit), "identity :: (value") && Str.contains(contents(*doc.edit), "identity(7)"), "one undo restores every use");
    sync_doc(doc);

    // A late response from an older version must never change the hover.
    clear_language_popup(ed);
    array_add(*ed.language.pending, .{ id = 999999, method = copy_string("textDocument/hover"), uri = copy_string(Lsp.uri(doc.path)), version = doc.edit.buffer.version - 1, cursor = doc.edit.cursor });
    stale, _ := from_json(Json_Value, "{\"id\":999999,\"result\":{\"contents\":\"stale hover\"}}");

    receive_language(ed, *stale);
    free_json(*stale);
    check(ed.hover.count == 0, "late response for an old document version is discarded");
    // Unsaved incremental replacement removes the error, including shifted UTF-16 columns.
    select_all(*doc.edit);
    insert_text(*doc.edit, "// é😀\nidentity :: (value: int) -> int { return value; }\nmain :: () { result := identity(7); }\n");
    sync_doc(doc);

    for 0..1499 {
        step(ui);
        if doc.diagnostic_version == doc.edit.buffer.version break;
        sleep_milliseconds(10);
    }

    errors := 0;
    for *diagnostic: doc.diagnostics.items if Lsp.number(Lsp.get(diagnostic, "severity")) == 1 errors += 1;

    check(doc.diagnostic_version == doc.edit.buffer.version && errors == 0, "unsaved incremental edit clears the error");

    for 0..1499 {
        step(ui);
        if doc.tokens_version == doc.edit.buffer.version || ed.language.failed break;
        sleep_milliseconds(10);
    }

    check(doc.tokens_version == doc.edit.buffer.version && doc.token_result_id.count > 0 && doc.tokens.count > 0, "semantic tokens follow the edit with a result id");
    before := copy_string(contents(*doc.edit));

    format_document(ed);
    check(Str.contains(peek(ed.status), "formatted"), "format document uses the shared formatter");
    undo_edit(*doc.edit);
    sync_doc(doc);
    check(contents(*doc.edit) == before, "format document is one undoable edit");
    free(before);
    renamed := tprint("%/renamed-language.jai", root);

    check(save_document_as(ed, renamed), "Save As succeeds for an LSP document");
    others := 0;
    for ed.language.pending if !begins_with(it.method, "textDocument/semanticTokens") others += 1;

    check(doc.path == renamed && doc.lsp_version == doc.edit.buffer.version && others == 0, "Save As opens the new LSP identity and retires old requests");
}

wait_language :: (ui: *UI_State, ed: *Editor) {
    for 0..1499 {
        step(ui);
        if ed.language.pending.count == 0 || ed.language.failed break;
        sleep_milliseconds(10);
    }
}
