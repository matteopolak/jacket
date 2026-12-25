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

// An editor on `a.jai` holding `text`, with no language server.
language_editor :: (t: *Test, ui: *UI_State, ed: *Editor, text: string) -> *Document {
    root := temp_dir(t);

    write_entire_file(tprint("%/a.jai", root), text);
    mounted(ui, ed, root);

    doc := open_document(ed, tprint("%/a.jai", root));

    frame(ui);
    frame(ui);

    return doc;
}

// What the server might send, handled as if it came.
server_sends :: (ed: *Editor, text: string) {
    message, _ := from_json(Json_Value, text);

    defer free_json(*message);

    push_ui(ed.ui);
    receive_language(ed, *message);
    pop_ui();
}

// A request the editor is waiting for.
awaiting :: (ed: *Editor, doc: *Document, method: string, id: int, version: int, cursor: int) {
    array_add(*ed.language.pending, .{ id = id, method = copy_string(method), uri = copy_string(Lsp.uri(doc.path)), version = version, cursor = cursor });
}

an_edit_of_an_empty_range_replaces_what_was_typed_since :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    doc := language_editor(t, *ui, *ed, "x.\n");

    move_caret(*doc.edit, 2);
    sync_doc(doc);

    items, _ := from_json(Json_Value, "[{\"label\":\"count\",\"textEdit\":{\"range\":{\"start\":{\"line\":0,\"character\":2},\"end\":{\"line\":0,\"character\":2}},\"newText\":\"count\"}}]");

    defer free_json(*items);
    adopt_completion(*ed, doc, *items, false, contents(*doc.edit), 2, 2);
    frame(*ui);
    focus_node(*ui, find_role(*ui, .TEXT_EDITOR));
    send_text(*ui, "co");
    frame(*ui);
    frame(*ui);
    send_key(*ui, .ENTER);
    frame(*ui);
    expect_equal(contents(*doc.edit), "x.count\n");
} @test

details_asked_of_an_earlier_list_are_dropped :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        ed.language.running = false;
        destroy(*ed.language.mutex);
        free(*ui);
        close_editor(*ed);
    }

    doc := language_editor(t, *ui, *ed, "re\n");

    move_caret(*doc.edit, 2);
    sync_doc(doc);

    items, _ := from_json(Json_Value, "[{\"label\":\"read\"}]");

    defer free_json(*items);
    adopt_completion(*ed, doc, *items, true, contents(*doc.edit), 2, 0);
    frame(*ui);
    frame(*ui);
    ed.completion.can_resolve = true;
    init(*ed.language.mutex);
    ed.language.running = true;
    completion_select(*ed, 0);

    asked: Lsp.Pending;

    // The request is the one still waiting, or what it would have carried.
    for ed.language.pending if it.method == "completionItem/resolve" asked = it;

    ed.language.running = false;
    adopt_completion(*ed, doc, *items, true, contents(*doc.edit), 2, 0);
    completion_resolved(*ed, asked, null);
    expect_equal(ed.completion.resolved.count, 0);
} @test

diagnostics_go_with_a_server_that_dies :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    doc := language_editor(t, *ui, *ed, "x\n");

    doc.diagnostics, _ = from_json(Json_Value, "[{\"range\":{\"start\":{\"line\":0,\"character\":0},\"end\":{\"line\":0,\"character\":1}},\"message\":\"old\"}]");
    // A server that ends at once.
    require(Lsp.start(*ed.language, "true", ed.root));

    for 0..999 {
        if !ed.language.running break;

        push_ui(*ui);
        poll_language(*ed);
        pop_ui();
        sleep_milliseconds(5);
    }

    expect_equal(doc.diagnostics.items.count, 0);
    expect(ed.language.failed);
} @test

a_refused_request_says_what_the_server_said :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    doc := language_editor(t, *ui, *ed, "x\n");

    awaiting(*ed, doc, "textDocument/rename", 3, doc.edit.buffer.version, view(doc).cursor);
    server_sends(*ed, "{\"id\":3,\"error\":{\"code\":-32602,\"message\":\"that name is taken\"}}");
    expect(contains(peek(ed.status), "that name is taken"));

    awaiting(*ed, doc, "textDocument/rename", 4, doc.edit.buffer.version, view(doc).cursor);
    move_caret(*doc.edit, 1);
    server_sends(*ed, "{\"id\":4,\"result\":{\"changes\":{}}}");
    expect(contains(peek(ed.status), "not renamed"));

    doc.token_result_id = copy_string("7");
    awaiting(*ed, doc, "textDocument/semanticTokens/full/delta", 5, doc.lsp_version, 0);
    server_sends(*ed, "{\"id\":5,\"error\":{\"code\":-32603,\"message\":\"unknown result\"}}");
    expect_equal(doc.token_result_id, "");
} @test

a_cancelled_completion_request_can_be_asked_again :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    language_editor(t, *ui, *ed, "x\n");
    ed.completion.request_id = 9;
    ed.language.ready = true;
    push_ui(*ui);
    language_request(*ed, "textDocument/hover");
    pop_ui();
    ed.language.ready = false;
    expect_equal(ed.completion.request_id, 0);
} @test

a_capability_that_is_false_is_not_one :: (t: *Test) {
    ed: Editor;
    provider, _ := from_json(Json_Value, "{\"legend\":{\"tokenTypes\":[\"type\"],\"tokenModifiers\":[]},\"full\":{\"delta\":false},\"range\":false}");

    defer {
        free_json(*provider);
        for ed.token_types free(it.data);

        array_free(ed.token_types);
    }

    set_token_legend(*ed, *provider);
    expect(ed.language.semantic_tokens);
    expect(!ed.language.semantic_delta && !ed.language.semantic_range);
} @test

altgr_types_and_runs_no_command :: (t: *Test) {
    #if OS != .MACOS {
        ui := headless(.{ width = 900, height = 600 });
        ed: Editor;

        defer {
            free(*ui);
            close_editor(*ed);
        }

        faults_editor(t, *ui, *ed);
        send_key(*ui, cast(Key_Code) #char "W", .{ ctrl = true, alt = true });
        frame(*ui);
        expect_equal(ed.docs.count, 1);
    }
} @test

a_name_can_change_only_its_case :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    faults_editor(t, *ui, *ed);
    write_entire_file(tprint("%/readme", ed.root), "x");
    set_target(*ed, tprint("%/readme", ed.root), false);
    push_ui(*ui);
    renamed := rename_entry(*ed, "README");

    pop_ui();
    expect(renamed);
    expect(file_exists(tprint("%/README", ed.root)));
    expect(!file_exists(tprint("%/README.renaming", ed.root)));
} @test
