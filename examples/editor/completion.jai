// Completion: the language server's list shown as a suggestion list at the word being typed. Typing goes on in the text and
// narrows the list; Up, Down, Enter, Tab and Escape are the list's. The list's order is the server's (by its sort text), the
// words it keeps are the ones the typed letters match in order, and a panel beside it shows the highlighted item's signature
// and documentation, asked for with `completionItem/resolve` when the list did not carry them.

// What a resolve answered for one item of the list.
Completion_Resolved :: struct {
    index: int; // of the item in the list
    detail: string; // owned; empty when the answer had none
    documentation: string; // owned
    plain: bool; // the documentation is plain text, not Markdown
    extra: Json_Value; // the item's `additionalTextEdits`
}

// The open completion list, and the request for the next one.
Completion :: struct {
    popup: Popup;
    doc: *Document; // what the list is for; null when there is no list
    group: int; // the editor group that asked
    items: Json_Value; // the server's list: its `items`
    text: string; // owned: the document's text when the list was asked for, which the item's ranges are about
    cursor: int; // where the caret was then
    start: int; // where the word being completed starts
    fresh: bool; // the items were replaced and the popup does not show them yet
    incomplete: bool; // the server wants asking again as the word grows
    word_length: int; // how long the word was when the list was last asked for
    session: int; // counts the lists, so an answer for an earlier one is known
    answer: int; // counts the answers adopted, a refreshed list too: an item is known by its place in one
    resolved: [..] Completion_Resolved;
    request_id: int; // the request waited for; 0 for none
    request_text: string; // owned: the text it was about
    request_cursor: int;
    manual: bool; // the user asked, so an empty answer says so
    can_resolve: bool; // the server answers `completionItem/resolve`
    triggers: string; // owned: the characters that ask for a list when typed
}

// The most items one list has: the server may name more, and the rest are not shown.
MAX_COMPLETION_ITEMS :: 5000;

// Ask the server for a list at the caret. `trigger` is the typed character that asked, or 0 when the user did; `again` is a
// request for a fuller list as the word grew.
completion_request :: (ed: *Editor, trigger: u32 = 0, again := false) {
    doc := active_document(ed);

    if !doc return;

    trigger_context := "{\"triggerKind\":1}";

    if trigger {
        character := cast(u8) trigger;

        trigger_context = tprint("{\"triggerKind\":2,\"triggerCharacter\":%}", Lsp.quote(string.{ 1, *character }));
    }

    if again trigger_context = "{\"triggerKind\":3}";

    id := language_request(ed, "textDocument/completion", tprint(",\"context\":%", trigger_context));

    if !id return;

    c := *ed.completion;

    free(c.request_text.data);
    c.request_text = copy_string(contents(view(doc)));
    c.request_cursor = view(doc).cursor;
    c.request_id = id;
    if !again c.manual = trigger == 0;
}

// Characters the user typed: one that the server names asks for a list.
completion_typed :: (ed: *Editor, doc: *Document, character: u32) {
    c := *ed.completion;

    if character >= 128 || !Str.ends_with(doc.path, ".jai") || doc != active_document(ed) return;

    for c.triggers if cast(u32) it == character completion_request(ed, character);
}

// What the language server said it can do: the characters that ask for a list and whether it resolves items.
read_completion_provider :: (ed: *Editor, provider: *Json_Value) {
    c := *ed.completion;

    free(c.triggers.data);
    c.triggers = "";
    c.can_resolve = false;

    if !provider return;

    resolve := Lsp.get(provider, "resolveProvider");

    c.can_resolve = resolve != null && resolve.kind == .BOOL && resolve.boolean;

    characters := Lsp.get(provider, "triggerCharacters");

    if !characters return;

    builder: Str.String_Builder;
    builder.allocator = temp;

    for *characters.items {
        text := Lsp.text(it);

        if text.count == 1 Str.append(*builder, text);
    }

    c.triggers = copy_string(Str.builder_to_string(*builder,, temp));
}

// An answer to a list request. The user may have typed since: letters that lengthen the word are fine, anything else makes the
// list stale. It replaces the list that is open, as the server's fuller answer for a longer word.
completion_reply :: (ed: *Editor, pending: Lsp.Pending, result: *Json_Value) {
    c := *ed.completion;

    if pending.id != c.request_id return;

    c.request_id = 0;

    doc := active_document(ed);

    if !doc || Lsp.uri(doc.path) != pending.uri {
        free(c.request_text.data);
        c.request_text = "";
        return;
    }

    items := result;
    incomplete := false;

    if result && result.kind == .OBJECT {
        items = Lsp.get(result, "items");
        flag := Lsp.get(result, "isIncomplete");
        incomplete = flag != null && flag.kind == .BOOL && flag.boolean;
    }

    if !items || items.items.count == 0 {
        if c.manual set_status(ed, "No completions");

        end_completion(ed);
        return;
    }

    if !typed_ahead(c.request_text, c.request_cursor, contents(view(doc)), view(doc).cursor) return;

    start := word_start(items, c.request_text, c.request_cursor);

    adopt_completion(ed, doc, items, incomplete, c.request_text, c.request_cursor, start);
}

// Whether `text` is `before` with letters of a word typed at `cursor`, and `caret` is after them.
typed_ahead :: (before: string, cursor: int, text: string, caret: int) -> bool {
    typed := text.count - before.count;

    if typed < 0 || cursor > before.count || caret != cursor + typed return false;
    if Str.slice(text, 0, cursor) != Str.slice(before, 0, cursor) return false;
    if Str.slice(text, cursor + typed, text.count - cursor - typed) != Str.slice(before, cursor, before.count - cursor) return false;

    for Str.slice(text, cursor, typed) if !identifier_byte(it) return false;

    return true;
}

// Where the word being completed starts: where the first item's edit starts when it is on the caret's line (a `#` or `"` can be
// part of it), else after the identifier letters before the caret.
word_start :: (items: *Json_Value, text: string, cursor: int) -> int {
    start := cursor;

    while start > 0 && identifier_byte(text[start - 1]) start -= 1;

    first := Lsp.get(at(items, 0), "textEdit");

    if first {
        range := Lsp.get(first, "range");

        if !range range = Lsp.get(first, "replace");
        if !range range = Lsp.get(first, "insert");

        if range {
            offset := Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "start")));
            end := offset;

            while end < cursor && text[end] != #char "\n" end += 1;

            if offset <= start && end == cursor start = offset;
        }
    }

    return start;
}

// Take `items` as the open list for `doc`: the popup shows them when the pane next looks (see `completion_sync`).
adopt_completion :: (ed: *Editor, doc: *Document, items: *Json_Value, incomplete: bool, text: string, cursor: int, start: int) {
    c := *ed.completion;
    encoded := to_json(items.*);
    reopened := c.doc == doc && is_open(c.popup);

    free_json(*c.items);
    c.items, _ = from_json(Json_Value, encoded);
    free(encoded);

    if c.items.items.count > MAX_COMPLETION_ITEMS c.items.items.count = MAX_COMPLETION_ITEMS;

    free(c.text.data);
    c.text = copy_string(text);
    c.cursor = cursor;
    c.start = start;
    c.doc = doc;
    c.group = doc.side;
    c.incomplete = incomplete;
    c.fresh = true;
    c.word_length = max(view(doc).cursor - start, 0);

    for *c.resolved free_resolved(it);

    array_reset(*c.resolved);

    if !reopened c.session += 1;

    c.answer += 1;

    bump(ed.popup_rev);
}

free_resolved :: (resolved: *Completion_Resolved) {
    free(resolved.detail.data);
    free(resolved.documentation.data);
    free_json(*resolved.extra);
    resolved.* = .{};
}

// Close the list and forget it. Safe to call when there is none, and from the popup's own close handler.
end_completion :: (ed: *Editor) {
    c := *ed.completion;
    popup := c.popup;

    forget_completion(c);
    close_popup(popup);
}

// Drop the list and what was learned about its items.
forget_completion :: (c: *Completion) {
    c.popup = .{};
    c.doc = null;
    c.fresh = false;
    c.request_id = 0;
    c.incomplete = false;
    free_json(*c.items);
    free(c.text.data);
    c.text = "";

    for *c.resolved free_resolved(it);

    array_reset(*c.resolved);
}

// Free what the editor keeps for completion. The UI is gone by then, and with it the popup.
free_completion :: (ed: *Editor) {
    c := *ed.completion;

    forget_completion(c);
    array_free(c.resolved);
    free(c.request_text.data);
    free(c.triggers.data);
    c.* = .{};
}

// The word being completed, if the caret is still in it: from the list's start to the caret, which may be only letters (and the
// `#` or `"` the list began with). Not valid when the caret left it.
completion_word :: (ed: *Editor, doc: *Document) -> string, bool {
    c := *ed.completion;
    text := contents(view(doc));
    caret := view(doc).cursor;

    if c.start > caret || caret > text.count return "", false;

    for at: c.start..caret {
        if at == caret break;

        if identifier_byte(text[at]) continue;

        // Only the first character of what the server's edit starts with may be a mark: `#`, a quote or a slash.
        if at == c.start && c.start < c.cursor && c.start < c.text.count && c.text[at] == text[at] continue;

        return "", false;
    }

    return Str.slice(text, c.start, caret - c.start), true;
}

// The suggestions of the list, in the server's order, for the popup.
completion_entries :: (ed: *Editor) -> [] Suggest_Item {
    c := *ed.completion;
    entries: [..] Suggest_Item;
    entries.allocator = temp;

    for *item, index: c.items.items {
        entry: Suggest_Item;

        entry.id = index;
        entry.label = Lsp.text(Lsp.get(item, "label"));
        entry.detail = Lsp.text(Lsp.get(item, "detail"));
        entry.filter_text = Lsp.text(Lsp.get(item, "filterText"));
        entry.sort_text = Lsp.text(Lsp.get(item, "sortText"));

        kind := Lsp.number(Lsp.get(item, "kind"));

        if kind >= 1 && kind <= 25 entry.kind = cast(Suggest_Kind) kind;

        // A label detail, such as the module an item comes from, says more at the right of a row than the long detail does.
        details := Lsp.get(item, "labelDetails");

        if details {
            summary := tprint("%%", Lsp.text(Lsp.get(details, "detail")), Lsp.text(Lsp.get(details, "description")));

            if summary.count entry.detail = Str.trim(summary);
        }

        array_add(*entries, entry);
    }

    return entries;
}

// Show the list, or update it for the word now before the caret: it narrows as the word grows and ends when the caret leaves the
// word or nothing matches. The pane calls it when the text or the caret changed.
completion_sync :: (pane: *Pane) {
    ed := pane.ed;
    doc := pane.doc;
    c := *ed.completion;

    if c.doc != doc || c.group != pane.group return;

    word, valid := completion_word(ed, doc);

    if !valid {
        end_completion(ed);
        return;
    }

    if !is_open(c.popup) {
        start := text_range_rect(ed.ui, pane.node, c.start, c.start);
        entries := completion_entries(ed);

        c.fresh = false;
        c.popup = suggest_list(ed.ui, start, entries, .{
            query = word,
            docs = suggest_docs(ed, completion_docs),
            on_accept = suggest_pick(ed, completion_accept),
            on_select = suggest_pick(ed, completion_select),
            on_close = handler(ed, end_completion),
        });

        if !suggest_shown(c.popup) end_completion(ed);

        return;
    }

    if c.fresh {
        c.fresh = false;
        suggest_replace(c.popup, completion_entries(ed));
    }

    if !suggest_query(c.popup, word) {
        end_completion(ed);
        return;
    }

    // A list that is not whole is asked for again as the word grows.
    if c.incomplete && word.count != c.word_length && c.request_id == 0 {
        c.word_length = word.count;
        completion_request(ed, 0, true);
    }
}

// The highlight moved to an item: ask for its details if the server resolves them and the list did not carry them.
completion_select :: (ed: *Editor, id: int) {
    c := *ed.completion;

    if !c.can_resolve || id < 0 || id >= c.items.items.count || find_resolved(c, id) return;

    item := *c.items.items[id];

    if Lsp.get(item, "documentation") && Lsp.get(item, "detail") return;

    doc := c.doc;

    if !doc return;

    uri := Lsp.uri(doc.path);

    for ed.language.pending {
        if it.method == "completionItem/resolve" && it.cursor == id && it.version == c.answer return;
    }

    Lsp.request(*ed.language, "completionItem/resolve", to_json(item.*,, temp), uri, c.answer, id);
}

find_resolved :: (c: *Completion, id: int) -> *Completion_Resolved {
    for *c.resolved if it.index == id return it;

    return null;
}

// What `completionItem/resolve` answered: keep its documentation, detail and extra edits, and show them.
completion_resolved :: (ed: *Editor, pending: Lsp.Pending, result: *Json_Value) {
    c := *ed.completion;
    id := pending.cursor;

    if pending.version != c.answer || !c.doc || id < 0 || id >= c.items.items.count || find_resolved(c, id) return;

    resolved: Completion_Resolved;

    resolved.index = id;

    if result {
        resolved.detail = copy_string(Lsp.text(Lsp.get(result, "detail")));
        text, plain := documentation_text(Lsp.get(result, "documentation"));

        resolved.documentation = copy_string(text);
        resolved.plain = plain;

        extra := Lsp.get(result, "additionalTextEdits");

        if extra && extra.kind == .ARRAY {
            encoded := to_json(extra.*);
            resolved.extra, _ = from_json(Json_Value, encoded);
            free(encoded);
        }
    }

    array_add(*c.resolved, resolved);
    suggest_refresh_docs(c.popup);
}

// The text of an item's `documentation`, which is a string or `{ kind, value }`, and whether it is plain text.
documentation_text :: (value: *Json_Value) -> string, bool {
    if !value return "", false;
    if value.kind == .STRING return value.text, true;

    return Lsp.text(Lsp.get(value, "value")), Lsp.text(Lsp.get(value, "kind")) == "plaintext";
}

// The panel beside the list: the item's signature, highlighted as code, then its documentation.
completion_docs :: (ed: *Editor, id: int, width: float) {
    c := *ed.completion;

    if id < 0 || id >= c.items.items.count return;

    item := *c.items.items[id];
    resolved := find_resolved(c, id);
    detail := Lsp.text(Lsp.get(item, "detail"));
    documentation, plain := documentation_text(Lsp.get(item, "documentation"));

    if resolved {
        if resolved.detail.count detail = resolved.detail;

        if resolved.documentation.count {
            documentation = resolved.documentation;
            plain = resolved.plain;
        }
    }

    for column(.{ gap = 8 }) {
        if detail.count code_block(detail, "jai");

        if documentation.count {
            if plain label(documentation, .{ wrap_width = width });
            else markdown(documentation, width);
        } else if !detail.count {
            label("No documentation", .{ muted = true });
        }
    }
}

// Put the item `id` in the text: its edit replaces the word, and its extra edits (an import, say) go where the server said, all as
// one undo step. The caret ends after the inserted text.
completion_accept :: (ed: *Editor, id: int) {
    c := *ed.completion;
    doc := c.doc;

    if !doc || id < 0 || id >= c.items.items.count return;

    item := *c.items.items[id];

    if Lsp.number(Lsp.get(item, "insertTextFormat")) == 2 {
        set_status(ed, "Snippet completion unsupported");
        end_completion(ed);
        return;
    }

    text := contents(view(doc));
    caret := view(doc).cursor;
    changes: [..] Text_Change;
    changes.allocator = temp;

    // The server's ranges are about the text of the request. Typing since then only lengthened the word, so a position before the
    // request's caret is where it was and one at or after it moved by what was typed.
    typed := text.count - c.text.count;

    // Where the request's position `at` is now.
    moved :: (at: int, cursor: int, typed: int, length: int) -> int {
        return clamp(ifx at < cursor then at else at + typed, 0, length);
    }

    main: Text_Change;

    main.start = c.start;
    main.end = caret;
    main.text = Lsp.text(Lsp.get(item, "insertText"));

    if !main.text.count main.text = Lsp.text(Lsp.get(item, "label"));

    edit := Lsp.get(item, "textEdit");

    if edit {
        range := Lsp.get(edit, "range");

        // Where the server offers both, the edit replaces the word's tail too.
        if !range range = Lsp.get(edit, "replace");
        if !range range = Lsp.get(edit, "insert");

        if range {
            // A range that starts at the request's caret starts where the typing since then did.
            start := Lsp.byte_offset(c.text, Lsp.read_position(Lsp.get(range, "start")));

            main.start = ifx start == c.cursor then start else moved(start, c.cursor, typed, text.count);
            main.end = moved(Lsp.byte_offset(c.text, Lsp.read_position(Lsp.get(range, "end"))), c.cursor, typed, text.count);
            main.text = Lsp.text(Lsp.get(edit, "newText"));
        }
    }

    main.end = max(main.end, main.start);

    extra := Lsp.get(item, "additionalTextEdits");
    resolved := find_resolved(c, id);

    if (!extra || !extra.items.count) && resolved extra = *resolved.extra;

    shift := 0;

    if extra {
        for *change: extra.items {
            range := Lsp.get(change, "range");
            start := moved(Lsp.byte_offset(c.text, Lsp.read_position(Lsp.get(range, "start"))), c.cursor, typed, text.count);
            end := moved(Lsp.byte_offset(c.text, Lsp.read_position(Lsp.get(range, "end"))), c.cursor, typed, text.count);

            // An edit inside the word's own range would fight the main one.
            if end > main.start && start < main.end continue;

            array_add(*changes, .{ start = start, end = end, text = Lsp.text(Lsp.get(change, "newText")) });

            if start <= main.start shift += Lsp.text(Lsp.get(change, "newText")).count - (end - start);
        }
    }

    array_add(*changes, main);

    quick_sort(changes, (a: Text_Change, b: Text_Change) -> int {
        return b.start - a.start;
    });

    begin_group(*doc.edit.buffer);

    for changes {
        select_range(doc, it.start, it.end);
        insert_text(view(doc), it.text);
    }

    end_group(*doc.edit.buffer);

    after := clamp(main.start + main.text.count + shift, 0, doc.edit.buffer.length);

    select_range(doc, after, after);
    end_completion(ed);
}
