// Ours: semantic tokens from the language server: decoding, moving through edits, and painting over the lexical colours.
#import "Basic";
#import "Extensions/Testing";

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
    decode_semantic_tokens(ed, doc, *data, TEXT);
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
