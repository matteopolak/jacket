// Main-thread LSP integration. Replies carry a document version and caret snapshot.
clear_language_popup :: (ed: *Editor) {
    clear_hover(ed);
    end_completion(ed);
}

// Take the hover text down. The completion list is left alone: it follows the text as it is typed.
clear_hover :: (ed: *Editor) {
    free(ed.hover);
    ed.hover = string.{};
    ed.hover_doc = null;
    bump(ed.popup_rev);
}

sync_language :: (ed: *Editor) {
    if !ed.language.ready || ed.language.failed return;

    for doc: ed.docs {
        if !Str.ends_with(doc.path, ".jai") || doc.lsp_version == doc.edit.buffer.version continue;

        text := contents(view(doc));
        uri := Lsp.uri(doc.path);
        version := doc.edit.buffer.version;

        if doc.lsp_version < 0 {
            Lsp.send(*ed.language, "textDocument/didOpen", tprint("{\"textDocument\":{\"uri\":%,\"languageId\":\"jai\",\"version\":%,\"text\":%}}", Lsp.quote(uri), version, Lsp.quote(text)));
        } else {
            Lsp.cancel_document(*ed.language, uri, keep_completion = true);
            change := tprint("{\"text\":%}", Lsp.quote(text));

            if ed.language.incremental change = Lsp.change(doc.lsp_text, text);

            Lsp.send(*ed.language, "textDocument/didChange", tprint("{\"textDocument\":{\"uri\":%,\"version\":%},\"contentChanges\":[%]}", Lsp.quote(uri), version, change));
        }

        free(doc.lsp_text);
        doc.lsp_text = copy_string(text);
        doc.lsp_version = version;
        request_semantic_tokens(ed, doc);
        free_json(*doc.diagnostics);
        array_reset(*doc.diagnostic_marks);
        bump(doc.diagnostics_rev);
        if doc == active_document(ed) clear_hover(ed);
    }
}

// Read what the server sent and send what changed. A timer calls it: see `poll_tick`.
poll_language :: (ed: *Editor) {
    client := *ed.language;
    if !client.running return;

    if client.failed {
        set_status(ed, "jailsp disconnected: language features unavailable");

        if client.errors.count log_error("jailsp: %", client.errors);

        clear_language_popup(ed);
        Lsp.stop(client);
        client.failed = true;

        // What the server said of the files is no longer kept up to date.
        for doc: ed.docs {
            free_json(*doc.diagnostics);
            array_reset(*doc.diagnostic_marks);
            bump(doc.diagnostics_rev);
        }

        return;
    }

    Lsp.poll(client);

    for 0..31 {
        body := Lsp.take_frame(client);
        if !body.count break;

        message, error := from_json(Json_Value, body);
        if error.kind == .NONE receive_language(ed, *message);
        else client.failed = true;

        free_json(*message);
        free(body);
    }

    sync_language(ed);
}

receive_language :: (ed: *Editor, message: *Json_Value) {
    method := Lsp.text(Lsp.get(message, "method"));
    params := Lsp.get(message, "params");

    if method == "textDocument/publishDiagnostics" {
        for doc: ed.docs {
            if Lsp.uri(doc.path) != Lsp.text(Lsp.get(params, "uri")) continue;

            version := Lsp.get(params, "version");
            if doc.lsp_version != doc.edit.buffer.version || (version && Lsp.number(version) != doc.lsp_version) return;

            diagnostics := Lsp.get(params, "diagnostics");
            if !diagnostics return;

            free_json(*doc.diagnostics);
            encoded := to_json(diagnostics.*);

            doc.diagnostic_version = doc.lsp_version;
            doc.diagnostics, _ = from_json(Json_Value, encoded);
            free(encoded);
            array_reset(*doc.diagnostic_marks);
            text := contents(view(doc));
            error_color := theme().error;

            for *diagnostic: doc.diagnostics.items {
                range := Lsp.get(diagnostic, "range");
                a := Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "start")));
                b := Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "end")));
                array_add(*doc.diagnostic_marks, .{ start = a, end = max(a + 1, b), color = error_color, underline = true });
            }

            bump(doc.diagnostics_rev);
        }

        return;
    }

    // The server asks for something: the only request that matters here is to fetch the tokens again.
    if method.count {
        if method == "workspace/semanticTokens/refresh" refresh_semantic_tokens(ed, Lsp.get(message, "id"));

        return;
    }

    id := Lsp.number(Lsp.get(message, "id"));
    pending, found := Lsp.finish(*ed.language, id);

    if !found return;

    defer Lsp.free_pending(*pending);
    result := Lsp.get(message, "result");

    if pending.method == "initialize" {
        if !result {
            ed.language.failed = true;
            return;
        }

        caps := Lsp.get(result, "capabilities");
        sync := Lsp.get(caps, "textDocumentSync");

        ed.language.incremental = Lsp.number(Lsp.get(sync, "change")) == 2 || Lsp.number(sync) == 2;
        encoding := Lsp.text(Lsp.get(caps, "positionEncoding"));
        if encoding.count && encoding != "utf-16" {
            ed.language.failed = true;
            return;
        }

        provider := Lsp.get(caps, "semanticTokensProvider");
        if provider set_token_legend(ed, provider);

        read_completion_provider(ed, Lsp.get(caps, "completionProvider"));

        Lsp.send(*ed.language, "initialized", "{}");
        ed.language.ready = true;
        set_status(ed, "jailsp ready");

        return;
    }

    problem := Lsp.get(message, "error");

    // A refusal of something the user asked for says why.
    if problem && (pending.method == "textDocument/rename" || pending.method == "textDocument/prepareRename" || pending.method == "textDocument/definition" || pending.method == "textDocument/hover") {
        set_status(ed, tprint("jailsp: %", Lsp.text(Lsp.get(problem, "message"))));

        if pending.id == ed.mouse_hover.request ed.mouse_hover.request = 0;

        return;
    }

    // A list that is open stays when asking for a fuller one fails.
    if problem && pending.method == "textDocument/completion" && !ed.completion.manual {
        if pending.id == ed.completion.request_id ed.completion.request_id = 0;

        return;
    }

    if Str.begins_with(pending.method, "textDocument/semanticTokens") {
        receive_semantic_tokens(ed, pending.method, pending.uri, pending.version, result);
        return;
    }

    // The answer to a hover the mouse asked for: it only needs the text to be the same.
    if pending.method == "textDocument/hover" && pending.id != 0 && pending.id == ed.mouse_hover.request {
        hovered := find_document(ed, ed.mouse_hover.doc_id);

        if hovered && Lsp.uri(hovered.path) == pending.uri && hovered.edit.buffer.version == pending.version mouse_hover_reply(ed, result);

        return;
    }

    // A list may be answered after the user typed on, and an item's details after the highlight moved: each checks for itself.
    if pending.method == "textDocument/completion" {
        completion_reply(ed, pending, result);
        return;
    }

    if pending.method == "completionItem/resolve" {
        completion_resolved(ed, pending, result);
        return;
    }

    doc := active_document(ed);
    if !doc || Lsp.uri(doc.path) != pending.uri || doc.edit.buffer.version != pending.version || view(doc).cursor != pending.cursor {
        if pending.method == "textDocument/rename" set_status(ed, "The symbol was not renamed: the text or the caret changed first");

        return;
    }

    if !result || result.kind == .NULL {
        set_status(ed, "No language result");
        return;
    }

    if pending.method == "textDocument/hover" {
        clear_language_popup(ed);
        ed.hover = copy_string(hover_text(Lsp.get(result, "contents")));
        ed.hover_doc = doc;
        ed.hover_cursor = view(doc).cursor;
        ed.hover_version = doc.edit.buffer.version;
        bump(ed.popup_rev);
    } else if pending.method == "textDocument/definition" {
        location := result;
        if result.kind == .ARRAY location = at(result, 0);

        path := Lsp.path_from_uri(Lsp.text(Lsp.get(location, "uri")));
        range := Lsp.get(location, "range");

        if !path.count return;

        free(ed.back_path);
        ed.back_path = copy_string(doc.path);
        ed.back_cursor = view(doc).cursor;
        target := open_document(ed, path);

        if !target return;

        at := Lsp.byte_offset(contents(*target.edit), Lsp.read_position(Lsp.get(range, "start")));

        select_range(target, at, at);
    } else if pending.method == "textDocument/prepareRename" {
        range := result;
        if Lsp.get(result, "range") range = Lsp.get(result, "range");

        text := contents(view(doc));
        start := Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "start")));
        end := Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "end")));

        set_contents(*ed.rename_field, string.{ end - start, text.data + start });
        ed.rename_open = true;
        bump(ed.popup_rev);
    } else if pending.method == "textDocument/rename" {
        edits, files := apply_workspace_edit(ed, result);

        set_status(ed, tprint("Renamed in % places in % files; each file's change is one undo step", edits, files));
    }
}

hover_text :: (value: *Json_Value) -> string {
    if !value return "";
    if value.kind == .STRING return value.text;
    if value.kind == .OBJECT return Lsp.text(Lsp.get(value, "value"));

    builder: Str.String_Builder;
    builder.allocator = temp;

    for *item: value.items {
        Str.append(*builder, hover_text(item));
        Str.append(*builder, "\n");
    }

    return Str.builder_to_string(*builder,, temp);
}

identifier_byte :: (c: u8) -> bool {
    return c >= 128 || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || (c >= 48 && c <= 57) || c == 95;
}

// Ask the server about the caret. `extra` is more members for the request's parameters, written as `,"name":value`. Returns the
// request's id, or 0 when the server is not there to ask.
language_request :: (ed: *Editor, method: string, extra := "") -> int {
    doc := active_document(ed);
    if !doc || !ed.language.ready || ed.language.failed || !Str.ends_with(doc.path, ".jai") return 0;

    sync_language(ed);
    uri := Lsp.uri(doc.path);

    Lsp.cancel_document(*ed.language, uri);
    ed.completion.request_id = 0;
    pos := Lsp.position(contents(view(doc)), view(doc).cursor);

    return Lsp.request(*ed.language, method, tprint("{\"textDocument\":{\"uri\":%},\"position\":{\"line\":%,\"character\":%}%}", Lsp.quote(uri), pos.line, pos.character, extra), uri, doc.edit.buffer.version, view(doc).cursor);
}

// F2 on a name: ask the server what the caret is on and whether it can be renamed.
begin_symbol_rename :: (ed: *Editor) {
    doc := active_document(ed);

    if !doc || !ed.language.ready || ed.language.failed || !Str.ends_with(doc.path, ".jai") {
        set_status(ed, "Rename needs the language server and a .jai file");
        return;
    }

    language_request(ed, "textDocument/prepareRename");
}

// The prompt at the caret: the new name, Enter to rename, Escape to leave it.
rename_prompt :: (ed: *Editor) {
    for column(.{ gap = 4 }) {
        label("Rename symbol", .{ muted = true, size = small_size() });

        field := text_field(*ed.rename_field, .{ placeholder = "New name", on_submit = handler(ed, submit_symbol_rename) });

        focus_node(context.ui, field);
        select_all(*ed.rename_field);
    }
}

// Send the new name to the server. The answer is applied by `receive_language`.
submit_symbol_rename :: (ed: *Editor) {
    doc := active_document(ed);
    name := contents(*ed.rename_field);

    ed.rename_open = false;
    bump(ed.popup_rev);

    if !doc || !name.count return;

    sync_language(ed);
    uri := Lsp.uri(doc.path);
    pos := Lsp.position(contents(view(doc)), view(doc).cursor);

    Lsp.cancel_document(*ed.language, uri);
    Lsp.request(*ed.language, "textDocument/rename", tprint("{\"textDocument\":{\"uri\":%},\"position\":{\"line\":%,\"character\":%},\"newName\":%}", Lsp.quote(uri), pos.line, pos.character, Lsp.quote(name)), uri, doc.edit.buffer.version, view(doc).cursor);
}

// Make the edits of a WorkspaceEdit's `changes` (a list of text edits for each file). Each file opens in a tab, open or not,
// and takes its edits as one undoable step, so the text can be checked and undone file by file; nothing is saved.
// Returns how many edits were made and in how many files.
apply_workspace_edit :: (ed: *Editor, edit: *Json_Value) -> edits: int, files: int {
    changes := Lsp.get(edit, "changes");

    if !changes return 0, 0;

    shown := get(ed.active);
    edits := 0;
    files := 0;

    for *member: changes.members {
        path := Lsp.path_from_uri(member.key);

        if !path.count continue;

        doc := open_document(ed, path);

        if !doc continue;

        edits += apply_text_edits(doc, *member.value);
        files += 1;
    }

    show_document(ed, shown);

    return edits, files;
}

Text_Change :: struct {
    start: int;
    end: int;
    text: string;
}

// Make the text edits of `list` in `doc` as one undoable step. They are made from the end backwards, so each one's offsets
// are still right when its turn comes. Returns how many.
apply_text_edits :: (doc: *Document, list: *Json_Value) -> int {
    text := contents(view(doc));
    changes: [..] Text_Change;
    changes.allocator = temp;

    for *item: list.items {
        range := Lsp.get(item, "range");

        array_add(*changes, .{ start = Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "start"))), end = Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "end"))), text = copy_string(Lsp.text(Lsp.get(item, "newText")),, temp) });
    }

    quick_sort(changes, (a: Text_Change, b: Text_Change) -> int {
        return b.start - a.start;
    });

    caret := view(doc).cursor;

    begin_group(*doc.edit.buffer);

    for changes {
        select_range(doc, it.start, it.end);
        insert_text(view(doc), it.text);

        if it.start < caret caret += it.text.count - (it.end - it.start);
    }

    end_group(*doc.edit.buffer);
    select_range(doc, clamp(caret, 0, doc.edit.buffer.length), clamp(caret, 0, doc.edit.buffer.length));

    return changes.count;
}

// The keys that ask the language server for something. `global_keys` offers each key press.
language_key :: (ed: *Editor, event: Input_Event) {
    if event.key == .F1 language_request(ed, "textDocument/hover");
    if event.key == .F12 language_request(ed, "textDocument/definition");
    if event.key == .SPACEBAR && event.mods.ctrl completion_request(ed);

    if event.key == .ARROW_LEFT && event.mods.alt && ed.back_path.count {
        doc := open_document(ed, ed.back_path);

        if !doc return;

        at := on_character(contents(*doc.edit), ed.back_cursor);
        select_range(doc, at, at);
    }
}

format_document :: (ed: *Editor) {
    doc := active_document(ed);
    if !doc return;

    config, _, failure := editor_format_config(doc.path);

    if failure.kind != .NONE {
        set_status(ed, Fmt.error_text(failure));
        return;
    }

    if Fmt.is_ignored(config, doc.path) {
        set_status(ed, "File ignored by formatter config");
        return;
    }

    formatted, problem := Fmt.format_source(contents(view(doc)), config);

    defer free(formatted);

    if problem.kind != .NONE {
        set_status(ed, Fmt.error_text(problem));
        return;
    }

    cursor := view(doc).cursor;

    select_all(view(doc));
    insert_text(view(doc), formatted);
    at := on_character(formatted, cursor);

    select_range(doc, at, at);
    set_status(ed, "Document formatted");
}

// The hover text, the completion list and the diagnostics of the document in `pane`. Each shows
// and hides itself: the panel is declared once.
language_panel :: (pane: *Pane) {
    effect(pane, language_popups);

    on_cleanup(pane, (pane: *Pane) {
        close_popup(pane.ed.hover_popup);
        close_popup(pane.ed.rename_popup);

        // The hover may hold the editor that goes away.
        close_mouse_hover(pane.ed);
        pane.ed.mouse_hover.node = null;

        if pane.ed.completion.doc == pane.doc && pane.ed.completion.group == pane.group end_completion(pane.ed);
    });
}

// Show the hover text as a popup hanging from the caret, and take it down when what it describes is stale. It is made again when
// the language results, the text or the caret change. The completion list follows the same changes, but it stays open while the
// user types on in its word.
language_popups :: (pane: *Pane) {
    ed := pane.ed;
    doc := pane.doc;

    get(ed.popup_rev);
    get(doc.version);
    get(doc.caret);
    get(ed.focus_group);

    // Only the side that has the keyboard has popups.
    if doc != active_document(ed) || pane.group != peek(ed.focus_group) {
        if ed.completion.doc == doc && ed.completion.group == pane.group end_completion(ed);

        return;
    }

    close_popup(ed.hover_popup);
    close_popup(ed.rename_popup);

    if ed.rename_open {
        ed.rename_popup = caret_popup(ed.ui, view(doc), ed, rename_prompt, .{ style = .{ padding = 8, width = 280 }, on_close = handler(ed, (ed: *Editor) {
            ed.rename_open = false;
        }) });
    }

    if ed.hover.count {
        ed.hover_popup = caret_popup(ed.ui, view(doc), ed, (ed: *Editor) {
            markdown(ed.hover, theme().popup_width);
        }, .{ style = .{ padding = 8 } });
    }

    completion_sync(pane);
}

read_format_file :: (path: string) -> string, bool {
    source, ok := read_entire_file(path);
    defer free(source);
    return copy_string(source,, temp), ok;
}

editor_format_config :: (path: string) -> Fmt.Format_Config, string, Fmt.Format_Error {
    push_allocator(temp);
    return Fmt.find_config(parent_directory(path), read_format_file);
}
