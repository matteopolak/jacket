// Resting the mouse on a word shows a popup under it: the diagnostics on that range, in the colour of their severity, and what
// the language server says about the symbol. Moving off the word, and off the popup with a little room to reach it, hides it.

HOVER_DELAY :: 0.4; // seconds the pointer rests before the popup shows
HOVER_GRACE :: 10.0; // points around the word and the popup the pointer may wander in

// What the pointer rests on.
Mouse_Hover :: struct {
    active: bool; // a target is set: the pointer is over a word
    doc_id: u64;
    start: int; // the word's bytes
    end: int;
    offset: int; // where the pointer is, for the server
    since: float64; // when the pointer came to rest on this word
    ticking: bool; // the timer that shows and hides the popup is armed
    popup: Popup;
    shown_start: int; // the word the popup is for
    request: int; // the id of the hover request the popup waits for; 0 when none
    text: string; // the server's answer for the shown word, owned
    node: *Node; // the text editor under the pointer
}

// The pointer moved over the text of `doc`: find the word under it and start or restart the wait.
mouse_moved :: (ed: *Editor, doc: *Document, node: *Node) {
    ui := ed.ui;
    hover := *ed.mouse_hover;

    hover.node = node;

    offset, over := text_offset_at(ui, node, ui.input.mouse_x, ui.input.mouse_y);
    start, end := hover_target(doc, offset, over);

    if is_open(hover.popup) {
        // Inside the word's or the popup's area, with room to cross the gap between them, the popup stays.
        if near_hover(ed) return;

        close_mouse_hover(ed);
    }

    if start == end {
        hover.active = false;
        hover.request = 0;
        return;
    }

    if hover.active && hover.doc_id == doc.id && hover.start == start && hover.end == end {
        hover.offset = offset;
        return;
    }

    // An answer still on its way is for the word the pointer has left.
    if hover.doc_id != doc.id || hover.start != start || hover.end != end hover.request = 0;

    hover.active = true;
    hover.doc_id = doc.id;
    hover.start = start;
    hover.end = end;
    hover.offset = offset;
    hover.since = ui.now;

    arm_hover_timer(ed);
}

// The bytes of what is under `offset`: a diagnostic's range, or else the identifier. Empty when the pointer is not over text.
hover_target :: (doc: *Document, offset: int, over: bool) -> start: int, end: int {
    if !over return 0, 0;

    text := contents(view(doc));

    for *diagnostic: doc.diagnostics.items {
        range := Lsp.get(diagnostic, "range");
        a := Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "start")));
        b := Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "end")));

        if offset >= a && offset <= max(b, a + 1) return a, max(b, a + 1);
    }

    if offset >= text.count || !identifier_byte(text[offset]) return 0, 0;

    start := offset;
    end := offset;

    while start > 0 && identifier_byte(text[start - 1]) start -= 1;
    while end < text.count && identifier_byte(text[end]) end += 1;

    return start, end;
}

// Whether the pointer is over the word or the popup, or close enough to both to be crossing between them.
near_hover :: (ed: *Editor) -> bool {
    ui := ed.ui;
    hover := *ed.mouse_hover;
    x := ui.input.mouse_x;
    y := ui.input.mouse_y;

    if hover.node {
        word := text_range_rect(ui, hover.node, hover.shown_start, hover.end);

        if contains(grown(word, HOVER_GRACE), x, y) return true;
    }

    popup := popup_node(hover.popup);

    return popup != null && contains(grown(popup.rect, HOVER_GRACE), x, y);
}

grown :: (rect: UI_Rect, by: float) -> UI_Rect {
    return .{ rect.x - by, rect.y - by, rect.w + 2 * by, rect.h + 2 * by };
}

// One timer, re-armed while there is a word waiting or a popup open: it shows the popup after the delay and takes it down when the
// pointer has gone.
arm_hover_timer :: (ed: *Editor) {
    hover := *ed.mouse_hover;

    if hover.ticking return;

    hover.ticking = true;
    after(0.05, handler(ed, hover_tick));
}

hover_tick :: (ed: *Editor) {
    hover := *ed.mouse_hover;

    hover.ticking = false;

    if is_open(hover.popup) {
        if !near_hover(ed) close_mouse_hover(ed);
    } else if hover.active && ed.ui.now - hover.since >= HOVER_DELAY {
        show_mouse_hover(ed);
    }

    if hover.active || is_open(hover.popup) arm_hover_timer(ed);
}

// Open the popup for the word the pointer rests on, and ask the server what it knows.
show_mouse_hover :: (ed: *Editor) {
    hover := *ed.mouse_hover;
    doc := find_document(ed, hover.doc_id);

    hover.active = false;

    if !doc || !hover.node return;

    free(hover.text.data);
    hover.text = "";
    hover.shown_start = hover.start;
    hover.request = 0;

    if ed.language.ready && !ed.language.failed && Str.ends_with(doc.path, ".jai") {
        sync_language(ed);
        uri := Lsp.uri(doc.path);
        pos := Lsp.position(contents(view(doc)), hover.offset);

        hover.request = Lsp.request(*ed.language, "textDocument/hover", tprint("{\"textDocument\":{\"uri\":%},\"position\":{\"line\":%,\"character\":%}}", Lsp.quote(uri), pos.line, pos.character), uri, doc.edit.buffer.version, view(doc).cursor);
    }

    if stopped(ed) && Str.ends_with(doc.path, ".jai") {
        Dap.evaluate_hover(*ed.debugger.client, expression_at(contents(view(doc)), hover.start, hover.end));
    }

    open_hover_popup(ed, doc);
}

// The expression a popup on the word at bytes `start` to `end` evaluates: the word and the names it is a
// member of, as `a.b.c`. Empty for what is no name.
expression_at :: (text: string, start: int, end: int) -> string {
    if start >= end || end > text.count || !identifier_byte(text[start]) return "";

    from := start;

    while from > 1 && text[from - 1] == #char "." && identifier_byte(text[from - 2]) {
        from -= 1;

        while from > 0 && identifier_byte(text[from - 1]) from -= 1;
    }

    if is_digit(text[from]) return "";

    return slice(text, from, end - from);
}

// "name = value" for the word of the popup, when the debugger has said what it is.
hover_value :: (ed: *Editor, doc: *Document) -> string {
    hover := *ed.mouse_hover;
    found := ed.debugger.client.hover;

    if !stopped(ed) || !found.value.count return "";
    if found.expression != expression_at(contents(view(doc)), hover.shown_start, hover.end) return "";

    return tprint("% = %", found.expression, found.value);
}

// The debugger answered: show the value if the pointer is still there.
debugger_hover_reply :: (ed: *Editor) {
    hover := *ed.mouse_hover;
    doc := find_document(ed, hover.doc_id);

    if !doc || !hover.node || !hover_value(ed, doc).count || !near_hover(ed) return;

    open_hover_popup(ed, doc);
    arm_hover_timer(ed);
}

// The server answered a hover the mouse asked for.
mouse_hover_reply :: (ed: *Editor, result: *Json_Value) {
    hover := *ed.mouse_hover;
    doc := find_document(ed, hover.doc_id);

    // A popup that waited for this answer opens now; one already open takes the text in.
    waiting := hover.request != 0;

    hover.request = 0;

    if !doc || !result || result.kind == .NULL return;

    free(hover.text.data);
    hover.text = copy_string(hover_text(Lsp.get(result, "contents")));

    if waiting || is_open(hover.popup) open_hover_popup(ed, doc);

    // Once it is open the timer takes it down when the pointer has gone.
    if is_open(hover.popup) arm_hover_timer(ed);
}

// Make the popup from the diagnostics on the word and the server's text; made again when the text arrives.
open_hover_popup :: (ed: *Editor, doc: *Document) {
    hover := *ed.mouse_hover;

    close_popup(hover.popup);

    if !hover.node return;

    if !diagnostics_at(doc, hover.start, hover.end).count && !hover.text.count && !hover_value(ed, doc).count {
        // Nothing to say yet; the answer may still come and open it.
        if hover.request return;

        return;
    }

    anchor := text_range_rect(ed.ui, hover.node, hover.start, hover.end);

    hover.popup = popup(ed.ui, anchor, ed, build_hover_popup, .{ placement = .BELOW, style = .{ padding = 8, gap = 6 } });
}

// The diagnostics whose range meets bytes `start` to `end`.
diagnostics_at :: (doc: *Document, start: int, end: int) -> [] *Json_Value {
    found: [..] *Json_Value;
    found.allocator = temp;

    text := contents(view(doc));

    for *diagnostic: doc.diagnostics.items {
        range := Lsp.get(diagnostic, "range");
        a := Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "start")));
        b := max(Lsp.byte_offset(text, Lsp.read_position(Lsp.get(range, "end"))), a + 1);

        if a < end && b > start array_add(*found, diagnostic);
    }

    return found;
}

build_hover_popup :: (ed: *Editor) {
    hover := *ed.mouse_hover;
    doc := find_document(ed, hover.doc_id);
    t := theme();

    if !doc return;

    value := hover_value(ed, doc);

    if value.count label(value, .{ wrap_width = t.popup_width, strong = true });

    for diagnostic: diagnostics_at(doc, hover.start, hover.end) {
        severity := Lsp.number(Lsp.get(diagnostic, "severity"));
        kind := Icon.ERROR;
        color := t.error;

        if severity == 2 {
            kind = .WARNING;
            color = t.warning;
        } else if severity > 2 {
            kind = .INFO;
            color = t.info;
        }

        // The icon stays beside the first line when the message wraps.
        for row(.{ gap = 6, align = .START }) {
            icon(kind, .{ size = t.icon_size, color = color });
            label(Lsp.text(Lsp.get(diagnostic, "message")), .{ color = color, wrap_width = t.popup_width - t.icon_size - 6 });
        }
    }

    if hover.text.count markdown(hover.text, t.popup_width);
}

// Take the popup down and forget the word.
close_mouse_hover :: (ed: *Editor) {
    hover := *ed.mouse_hover;

    close_popup(hover.popup);
    hover.active = false;
    hover.request = 0;
}

free_mouse_hover :: (ed: *Editor) {
    free(ed.mouse_hover.text.data);
    ed.mouse_hover.text = "";
}
