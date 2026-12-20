// Completion in the editor: the list follows the typed word, shows the highlighted item's documentation, and accepting applies the
// server's edits.
#import "Basic";
#import "Extensions/Testing";

COMPLETION_TEST_ITEMS :: #string END
[
 {"label":"request_path","kind":3,"detail":"(a: int) -> int","sortText":"2","documentation":{"kind":"markdown","value":"Opens the prompt."},"textEdit":{"range":{"start":{"line":1,"character":0},"end":{"line":1,"character":3}},"newText":"request_path"}},
 {"label":"request_close","kind":3,"sortText":"1","documentation":"Closes it.","additionalTextEdits":[{"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":0}},"newText":"#import \"Http\";\n"}],"textEdit":{"range":{"start":{"line":1,"character":0},"end":{"line":1,"character":3}},"newText":"request_close"}},
 {"label":"other","kind":6,"sortText":"3"}
]
END

// An editor showing `a.jai` with "req" typed on its second line and the list above adopted for it.
completion_editor :: (root: string, ui: *UI_State, ed: *Editor) -> *Document {

    write_entire_file(tprint("%/a.jai", root), "first\nreq\n");
    mounted(ui, ed, root);

    doc := open_document(ed, tprint("%/a.jai", root));

    frame(ui);
    frame(ui);
    at := find_index_from_left(contents(*doc.edit), "req") + 3;

    move_caret(*doc.edit, at);
    sync_doc(doc);
    frame(ui);
    frame(ui);

    items, _ := from_json(Json_Value, COMPLETION_TEST_ITEMS);

    defer free_json(*items);
    adopt_completion(ed, doc, *items, false, contents(*doc.edit), doc.edit.cursor, at - 3);
    frame(ui);
    frame(ui);

    return doc;
}

the_list_follows_the_server_order_and_shows_the_highlighted_docs :: (t: *Test) {
    root := copy_string(temp_dir(t));

    defer free(root.data);
    ui := headless(.{ width = 1600, height = 700, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    completion_editor(root, *ui, *ed);

    expect(is_open(ed.completion.popup));
    expect(find_role(*ui, .TEXT_FIELD) == null);

    // sortText puts request_close first, and its documentation is the panel's.
    expect_equal(suggest_selected(ed.completion.popup), 1);
    expect(find_label(*ui, "Closes it.") != null);

    send_key(*ui, .ARROW_DOWN);
    frame(*ui);
    expect_equal(suggest_selected(ed.completion.popup), 0);
    expect(find_label(*ui, "Opens the prompt.") != null);
    expect(find_label(*ui, "Closes it.") == null);
} @test

typing_narrows_the_list_and_leaving_the_word_closes_it :: (t: *Test) {
    root := copy_string(temp_dir(t));

    defer free(root.data);
    ui := headless(.{ width = 1600, height = 700, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    doc := completion_editor(root, *ui, *ed);

    focus_node(*ui, find_role(*ui, .TEXT_EDITOR));
    send_text(*ui, "u");
    frame(*ui);
    frame(*ui);
    expect(is_open(ed.completion.popup));
    expect_equal(suggest_shown(ed.completion.popup), 2);

    send_text(*ui, "x");
    frame(*ui);
    frame(*ui);
    expect(!is_open(ed.completion.popup));

    expect(contents(*doc.edit) == "first\nrequx\n");
} @test

accepting_replaces_the_word_and_adds_the_extra_edits_as_one_step :: (t: *Test) {
    root := copy_string(temp_dir(t));

    defer free(root.data);
    ui := headless(.{ width = 1600, height = 700, system_fonts = true });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    doc := completion_editor(root, *ui, *ed);

    focus_node(*ui, find_role(*ui, .TEXT_EDITOR));
    send_text(*ui, "u");
    frame(*ui);
    frame(*ui);

    send_key(*ui, .ENTER);
    frame(*ui);

    // The word "requ" became request_close, and the import went on the first line.
    expect_equal(contents(*doc.edit), "#import \"Http\";\nfirst\nrequest_close\n");
    expect_equal(doc.edit.cursor, find_index_from_left(contents(*doc.edit), "request_close") + 13);
    expect(!is_open(ed.completion.popup));

    expect(undo_edit(*doc.edit));
    expect_equal(contents(*doc.edit), "first\nrequ\n");
} @test
