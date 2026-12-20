#import "Unicode";

// Semantic tokens from the language server, painted over the lexical highlighter. The server's answer is
// kept until the next one arrives, and shifted through the edits made since, so typing never flashes the
// colours off: the tokens before the first changed byte stay, the ones after the last move with the text,
// and the ones in between wait for the new answer.

// A classified range of a document: byte offsets in the text, and what it is.
Semantic_Run :: struct {
    start: int;
    end: int;
    role: Syntax_Role;
}

// The server's legend: the names a token's type and modifier numbers stand for. The names are copied.
set_token_legend :: (ed: *Editor, provider: *Json_Value) {
    for ed.token_types free(it.data);
    for ed.token_modifiers free(it.data);

    array_reset(*ed.token_types);
    array_reset(*ed.token_modifiers);

    legend := Lsp.get(provider, "legend");

    if !legend return;

    types := Lsp.get(legend, "tokenTypes");
    modifiers := Lsp.get(legend, "tokenModifiers");

    if types for *name: types.items array_add(*ed.token_types, copy_string(Lsp.text(name)));
    if modifiers for *name: modifiers.items array_add(*ed.token_modifiers, copy_string(Lsp.text(name)));

    ed.language.semantic_tokens = ed.token_types.count > 0 && Lsp.get(provider, "full") != null;
}

// Ask for the tokens of `doc`, whose text the server has at version `doc.lsp_version`. An older request is cancelled.
request_semantic_tokens :: (ed: *Editor, doc: *Document) {
    if !ed.language.semantic_tokens || doc.lsp_version < 0 return;

    uri := Lsp.uri(doc.path);

    Lsp.cancel_document(*ed.language, uri, tokens = true);
    Lsp.request(*ed.language, "textDocument/semanticTokens/full", tprint("{\"textDocument\":{\"uri\":%}}", Lsp.quote(uri)), uri, doc.lsp_version, 0);
}

// Take the answer to a token request: replace the document's tokens when it is for the text the server was last
// given, and drop it otherwise (a newer request is on its way).
receive_semantic_tokens :: (ed: *Editor, uri: string, version: int, result: *Json_Value) {
    for doc: ed.docs {
        if Lsp.uri(doc.path) != uri continue;

        if version != doc.lsp_version || !result return;

        data := Lsp.get(result, "data");

        if !data return;

        decode_semantic_tokens(ed, doc, data, doc.lsp_text);

        return;
    }
}

// The runs of a token array: five numbers a token, each relative to the one before (line, start, length in UTF-16
// units, type, modifiers). `text` is the document text the numbers describe; it is kept for shifting the runs.
decode_semantic_tokens :: (ed: *Editor, doc: *Document, data: *Json_Value, text: string) {
    array_reset(*doc.tokens);

    at := 0; // byte offset of the last token's start
    units := 0; // UTF-16 units from the start of its line to `at`
    count := data.items.count / 5;

    for token: 0..count - 1 {
        delta_line := Lsp.number(*data.items[token * 5]);
        delta_start := Lsp.number(*data.items[token * 5 + 1]);
        length := Lsp.number(*data.items[token * 5 + 2]);
        type := Lsp.number(*data.items[token * 5 + 3]);
        bits := Lsp.number(*data.items[token * 5 + 4]);

        if delta_line > 0 {
            at = line_start_after(text, at, delta_line);
            units = 0;
        }

        start, start_units := advance_units(text, at, units, units + delta_start);
        end, _ := advance_units(text, start, start_units, start_units + length);

        at = start;
        units = start_units;

        if type < 0 || type >= ed.token_types.count || end <= start continue;

        modifiers: Semantic_Modifiers;

        for ed.token_modifiers {
            if bits & (1 << it_index) modifiers |= modifier_flag(it);
        }

        role, known := syntax_role(ed.token_types[type], modifiers);

        if known array_add(*doc.tokens, .{ start, end, role });
    }

    free(doc.token_text);
    doc.token_text = copy_string(text);
    doc.view_version = -1;
}

// The Semantic_Modifiers flag of a legend name; none for a name it does not know.
modifier_flag :: (name: string) -> Semantic_Modifiers {
    if name == "declaration" return .DECLARATION;
    if name == "readonly" return .READONLY;
    if name == "macro" return .MACRO;
    if name == "documentation" return .DOCUMENTATION;
    if name == "deprecated" return .DEPRECATED;
    if name == "test" return .TEST;

    return 0;
}

// The runs of `doc` as they sit in its text now: the tokens of the text the server saw, moved through what was
// typed since. Cheap when nothing changed since the last call.
current_runs :: (doc: *Document) -> [] Semantic_Run {
    version := doc.edit.buffer.version;

    if doc.view_version == version return doc.view;

    text := contents(*doc.edit);
    old := doc.token_text;
    shortest := min(old.count, text.count);
    prefix := 0;

    while prefix < shortest && old[prefix] == text[prefix] prefix += 1;

    suffix := 0;

    while suffix < shortest - prefix && old[old.count - 1 - suffix] == text[text.count - 1 - suffix] suffix += 1;

    shift := text.count - old.count;

    array_reset(*doc.view);

    for doc.tokens {
        if it.end <= prefix array_add(*doc.view, it);
        else if it.start >= old.count - suffix array_add(*doc.view, .{ it.start + shift, it.end + shift, it.role });
    }

    doc.view_version = version;

    return doc.view;
}

// Appends the spans of the semantic runs that touch the line `[line_start, line_start + line.count)`.
semantic_spans :: (doc: *Document, line_start: int, line: string, t: *Theme, spans: *[..] Highlight_Span) {
    runs := current_runs(doc);
    line_end := line_start + line.count;

    // The first run that ends after the line starts: the runs do not overlap and are in order.
    low := 0;
    high := runs.count;

    while low < high {
        middle := (low + high) / 2;

        if runs[middle].end > line_start high = middle;
        else low = middle + 1;
    }

    for low..runs.count - 1 {
        run := runs[it];

        if run.start >= line_end break;

        array_add(spans, .{ max(run.start, line_start) - line_start, min(run.end, line_end) - line_start, syntax_color(t, run.role) });
    }
}

// Release what a document keeps of its tokens.
free_semantic :: (doc: *Document) {
    array_free(doc.tokens);
    array_free(doc.view);
    free(doc.token_text);
}

#scope_file

// The byte offset after `lines` line breaks, counted from `from`.
line_start_after :: (text: string, from: int, lines: int) -> int {
    at := from;
    left := lines;

    while at < text.count && left > 0 {
        if text[at] == 10 || text[at] == 13 {
            left -= 1;
            if text[at] == 13 && at + 1 < text.count && text[at + 1] == 10 at += 1;
        }

        at += 1;
    }

    return at;
}

// Move from byte `at`, which is `units` UTF-16 units into its line, to `target` units; stops at the line's end.
advance_units :: (text: string, at: int, units: int, target: int) -> int, int {
    cursor := at;
    count := units;

    while cursor < text.count && text[cursor] != 10 && text[cursor] != 13 {
        code, width, _ := character_utf8_to_utf32(text.data + cursor, text.count - cursor);
        width = max(width, 1);
        step := ifx code > 0xffff then 2 else 1;

        if count + step > target break;

        count += step;
        cursor += width;
    }

    return cursor, count;
}
