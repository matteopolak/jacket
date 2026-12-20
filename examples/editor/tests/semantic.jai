// Ours: semantic tokens from the language server: decoding, moving through edits, and painting over the lexical colours.
#import "Basic";
#import "Extensions/Testing";
#import "Thread";

TEXT :: "a😀b := 1;\nfoo();";

// A document with the text above and a legend of keyword, variable and function types and the readonly modifier.
semantic_fixture :: (t: *Test, ui: *UI_State, ed: *Editor) -> *Document {
    root := temp_dir(t);

    write_entire_file(tprint("%/s.jai", root), TEXT);
    mounted(ui, ed, root);

    for string.["keyword", "variable", "function"] array_add(*ed.token_types, copy_string(it));

    array_add(*ed.token_modifiers, copy_string("readonly"));

    return open_document(ed, tprint("%/s.jai", root));
}

decode_fixture :: (ed: *Editor, doc: *Document) {
    // `b` (variable, readonly) after the emoji, then `foo` (function) on the next line.
    data, error := from_json(Json_Value, "[0,3,1,1,1, 1,0,3,2,0]");

    defer free_json(*data);
    expect(error.kind == .NONE);
    decode_semantic_tokens(ed, doc, token_numbers(*data), TEXT);
}

tokens_decode_to_byte_offsets_and_roles :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    doc := semantic_fixture(t, *ui, *ed);

    decode_fixture(*ed, doc);

    expect_equal(doc.tokens.count, 2);
    expect_equal(doc.tokens[0].start, 5); // after a and a four-byte, two-unit emoji
    expect_equal(doc.tokens[0].end, 6);
    expect(doc.tokens[0].role == .CONSTANT); // a read-only variable
    expect_equal(doc.tokens[1].start, 13);
    expect_equal(doc.tokens[1].end, 16);
    expect(doc.tokens[1].role == .FUNCTION);
} @test

tokens_move_with_edits_and_drop_when_edited :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    doc := semantic_fixture(t, *ui, *ed);

    decode_fixture(*ed, doc);

    runs := current_runs(doc);

    expect_equal(runs.count, 2);

    // Text typed in front moves both; the old colours stay until the server answers.
    select_range(doc, 0, 0);
    insert_text(*doc.edit, "zz");
    runs = current_runs(doc);
    expect_equal(runs.count, 2);
    expect_equal(runs[0].start, 7);
    expect_equal(runs[1].start, 15);

    // Text typed between them moves only the later one.
    undo_edit(*doc.edit);
    select_range(doc, 8, 8);
    insert_text(*doc.edit, "\n");
    runs = current_runs(doc);
    expect_equal(runs.count, 2);
    expect_equal(runs[0].start, 5);
    expect_equal(runs[1].start, 14);

    // A token that was typed into waits for the next answer.
    undo_edit(*doc.edit);
    select_range(doc, 14, 15);
    insert_text(*doc.edit, "x");
    runs = current_runs(doc);
    expect_equal(runs.count, 1);
    expect_equal(runs[0].start, 5);
} @test

semantic_colours_win_over_the_lexical_ones :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    doc := semantic_fixture(t, *ui, *ed);

    decode_fixture(*ed, doc);

    push_ui(*ui);
    defer pop_ui();

    custom := editor_theme();

    custom.syntax_function = rgb(3, 0, 0);
    custom.syntax_constant = rgb(5, 0, 0);
    set_theme(custom);

    spans: [..] Highlight_Span;

    spans.allocator = temp;
    highlight_jai("foo();", 13, doc, *spans);

    expect(spans.count > 0);
    expect_equal(spans[0].start, 0);
    expect_equal(spans[0].end, 3);
    expect_equal(spans[0].color, custom.syntax_function);

    // The line before: `b` is a constant, from the server; the lexical colours still cover the rest.
    spans.count = 0;
    highlight_jai("a😀b := 1;", 0, doc, *spans);
    expect_equal(spans[0].start, 5);
    expect_equal(spans[0].color, custom.syntax_constant);

    found_number := false;

    for spans if it.start == 10 found_number = true;

    expect(found_number);
} @test

// `numbers` with `removed` of them at `start` replaced by `inserted`: what one delta edit means.
spliced :: (numbers: [] int, start: int, removed: int, inserted: [] int) -> [..] int {
    result: [..] int;
    result.allocator = temp;

    for 0..start - 1 array_add(*result, numbers[it]);
    for inserted array_add(*result, it);
    for start + removed..numbers.count - 1 array_add(*result, numbers[it]);

    return result;
}

numbers_of :: (text: string) -> [] int {
    value, error := from_json(Json_Value, text);

    defer free_json(*value);
    expect(error.kind == .NONE);

    return token_numbers(*value);
}

wanted_after :: (index: int, before: [] int) -> [..] int {
    if index == 0 return spliced(before, 5, 0, int.[0, 5, 2, 0, 0]);
    if index == 1 return spliced(before, 10, 5, int.[]);
    if index == 2 return spliced(before, 3, 5, int.[2, 0, 0, 1, 0]);
    if index == 3 return spliced(before, 0, 15, int.[0, 0, 4, 2, 0]);

    return spliced(spliced(before, 5, 5, int.[]), 0, 0, int.[1, 1, 1, 1, 1]);
}

delta_edits_give_what_a_full_answer_would :: (t: *Test) {
    before := numbers_of("[0,3,1,1,1, 1,0,3,2,0, 2,0,2,0,0]");

    // An insert, a delete, an edit that spans two tokens, a replacement of everything, and two edits in one answer.
    cases := string.[
        "[{\"start\":5,\"deleteCount\":0,\"data\":[0,5,2,0,0]}]",
        "[{\"start\":10,\"deleteCount\":5,\"data\":[]}]",
        "[{\"start\":3,\"deleteCount\":5,\"data\":[2,0,0,1,0]}]",
        "[{\"start\":0,\"deleteCount\":15,\"data\":[0,0,4,2,0]}]",
        "[{\"start\":0,\"deleteCount\":0,\"data\":[1,1,1,1,1]},{\"start\":5,\"deleteCount\":5,\"data\":[]}]",
    ];

    for cases {
        text := it;
        which := it_index;
        edits, error := from_json(Json_Value, text);

        expect(error.kind == .NONE);

        applied: [..] int;
        applied.allocator = temp;

        for before array_add(*applied, it);

        expect(apply_token_edits(*applied, *edits), text);

        wanted := wanted_after(which, before);

        expect_equal(applied.count, wanted.count);

        for position: 0..min(applied.count, wanted.count) - 1 {
            expect_equal(applied[position], wanted[position]);
        }

        free_json(*edits);
    }

    // An edit that does not fit changes nothing.
    bad, _ := from_json(Json_Value, "[{\"start\":12,\"deleteCount\":9,\"data\":[]}]");

    kept: [..] int;
    kept.allocator = temp;

    for before array_add(*kept, it);

    expect(!apply_token_edits(*kept, *bad));
    expect_equal(kept.count, before.count);
    free_json(*bad);
} @test

// The answer to a token request, as the server would send it.
answer :: (ed: *Editor, method: string, doc: *Document, version: int, body: string) {
    result, error := from_json(Json_Value, body);

    defer free_json(*result);
    expect(error.kind == .NONE);
    receive_semantic_tokens(ed, method, Lsp.uri(doc.path), version, *result);
}

full_then_delta_answers_keep_the_result_id_and_the_runs :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        free(*ui);
        close_editor(*ed);
    }

    doc := semantic_fixture(t, *ui, *ed);

    doc.lsp_text = copy_string(TEXT);
    doc.lsp_version = 7;

    // A range answer fills in a document with no colours: `b` only.
    answer(*ed, "textDocument/semanticTokens/range", doc, 7, "{\"data\":[0,3,1,1,0]}");
    expect_equal(doc.tokens.count, 1);
    expect_equal(doc.token_result_id, "");

    // The full answer replaces it and brings the result id.
    answer(*ed, "textDocument/semanticTokens/full", doc, 7, "{\"resultId\":\"r1\",\"data\":[0,3,1,1,0, 1,0,3,2,0]}");
    expect_equal(doc.tokens.count, 2);
    expect_equal(doc.token_result_id, "r1");
    expect_equal(doc.tokens_version, 7);

    // A late range answer does not cut it back.
    answer(*ed, "textDocument/semanticTokens/range", doc, 7, "{\"data\":[0,3,1,1,0]}");
    expect_equal(doc.tokens.count, 2);

    // A delta changes the numbers it names: `foo` becomes a keyword.
    answer(*ed, "textDocument/semanticTokens/full/delta", doc, 7, "{\"resultId\":\"r2\",\"edits\":[{\"start\":8,\"deleteCount\":1,\"data\":[0]}]}");
    expect_equal(doc.token_result_id, "r2");
    expect_equal(doc.tokens.count, 2);
    expect(doc.tokens[1].role == .KEYWORD);

    // The runs equal what a full answer with the same numbers gives.
    expect_equal(doc.token_data.count, 10);

    // An answer for an older text is dropped.
    answer(*ed, "textDocument/semanticTokens/full", doc, 6, "{\"resultId\":\"old\",\"data\":[]}");
    expect_equal(doc.token_result_id, "r2");

    // A delta that does not fit is forgotten, and the next request asks for everything.
    answer(*ed, "textDocument/semanticTokens/full/delta", doc, 7, "{\"resultId\":\"r3\",\"edits\":[{\"start\":40,\"deleteCount\":1,\"data\":[]}]}");
    expect_equal(doc.token_result_id, "");
    expect_equal(doc.token_data.count, 0);
} @test

queued :: (ed: *Editor, text: string) -> bool {
    for ed.language.outgoing if Str.contains(it, text) return true;

    return false;
}

refresh_asks_again_and_is_answered :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        ed.language.running = false;
        destroy(*ed.language.mutex);

        free(*ui);
        close_editor(*ed);
    }

    doc := semantic_fixture(t, *ui, *ed);

    // A server that is ready, with tokens, deltas and ranges.
    init(*ed.language.mutex);
    ed.language.running = true;
    ed.language.ready = true;
    ed.language.semantic_tokens = true;
    ed.language.semantic_delta = true;
    ed.language.semantic_range = true;
    doc.lsp_version = 3;

    refresh, error := from_json(Json_Value, "{\"jsonrpc\":\"2.0\",\"id\":\"jai-refresh-1\",\"method\":\"workspace/semanticTokens/refresh\"}");

    defer free_json(*refresh);
    expect(error.kind == .NONE);

    // No colours yet: everything, and the lines in view.
    receive_language(*ed, *refresh);
    expect(queued(*ed, "\"id\":\"jai-refresh-1\",\"result\":null"));
    expect(queued(*ed, "textDocument/semanticTokens/full\""));
    expect(queued(*ed, "textDocument/semanticTokens/range"));

    // With a result id: only what changed since it, and no range.
    for ed.language.outgoing free(it);

    ed.language.outgoing.count = 0;
    array_add(*doc.tokens, .{ 5, 6, .CONSTANT });
    doc.token_result_id = copy_string("r9");
    doc.token_uri = copy_string(Lsp.uri(doc.path));

    receive_language(*ed, *refresh);
    expect(queued(*ed, "semanticTokens/full/delta"));
    expect(queued(*ed, "\"previousResultId\":\"r9\""));
    expect(!queued(*ed, "semanticTokens/range"));
    expect(!queued(*ed, "semanticTokens/full\""));

} @test

the_ready_status_names_the_server_and_lists_no_shortcuts :: (t: *Test) {
    ui := headless(.{ width = 900, height = 600 });
    ed: Editor;

    defer {
        ed.language.running = false;
        destroy(*ed.language.mutex);

        free(*ui);
        close_editor(*ed);
    }

    semantic_fixture(t, *ui, *ed);

    init(*ed.language.mutex);
    ed.language.running = true;

    id := Lsp.request(*ed.language, "initialize", "{}");
    reply, error := from_json(Json_Value, tprint("{\"jsonrpc\":\"2.0\",\"id\":%,\"result\":{\"capabilities\":{}}}", id));

    defer free_json(*reply);
    expect(error.kind == .NONE);

    receive_language(*ed, *reply);

    expect(ed.language.ready);
    expect_equal(peek(ed.status), "jailsp ready");
} @test
