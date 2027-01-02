// Editable text: the `Text_Edit` model (a buffer, a cursor, a selection and a scroll position) and
// the `text_editor` and `text_field` widgets that show and edit one.
//
// The model works without a UI, so editing is testable on its own; the widgets turn the frame's
// pointer and keyboard input into calls on it. Cursor movement is by grapheme cluster, by word and
// by line, and vertical movement keeps its column as a goal x position.

// A piece of text being edited. Zero is empty; release it with `free`.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "hello");
// move_caret(*edit, 5);
// insert_text(*edit, " world");
// assert(contents(*edit) == "hello world");
// ```
Text_Edit :: struct {
    buffer: Text_Buffer; // the text, unless another view's is shared: use `text_buffer`
    source: *Text_Edit; // the view whose text this one shows, set by `share_text`
    composition: string; // transient marked text, outside the document and undo history
    composing: bool;
    composition_cursor: int; // byte position inside the marked text
    cursor: int; // byte offset of the caret
    anchor: int; // the other end of the selection (equal to `cursor` when nothing is selected)
    goal_x: float = -1; // x position vertical movement tries to keep; -1 when not set
    scroll_x: float; // how far the view is scrolled, in points
    scroll_y: float;
    single_line: bool; // line breaks are refused, whichever widget shows this edit
    dragging: bool; // a mouse drag is selecting
    follow_version: int; // the buffer version and caret the view last scrolled to show
    follow_cursor: int = -1;
    caret_rect: UI_Rect; // where the caret was last painted, in window points: anchor a popup to it; zero until painted
    caret_time: float64; // the last time the caret moved, so it is solid while moving
    marks: [..] Text_Mark; // ranges drawn with a background or an underline: see `set_marks`
    widths: *Line_Widths; // the width of each line, for the horizontal scroll range; null until one was needed
    line_anchors: *Line_Anchors; // the marks of `set_line_marks`; null while there are none
    scope: *Scope; // owns the signals below; made when a widget or a reader first watches this edit
    revision: *Signal(int); // bumped by every change; null until watched
    caret: *Signal(int);
    selection: *Signal(Selection_Span);
    selected: *Signal(bool);
}

// The selected range of a `Text_Edit`, as byte offsets. With nothing selected both are the caret.
Selection_Span :: struct {
    start: int;
    end: int;
}

// A coloured range of one line, produced by an editor's highlight procedure.
//
// ```jai,no_run
// paint_comments :: (line: string, line_start: int, data: *void, spans: *[..] Highlight_Span) {
//     if line.count >= 2 && line[0] == #char "/" && line[1] == #char "/" {
//         array_add(spans, .{ 0, line.count, rgb(120, 140, 120) });
//     }
// }
// ```
Highlight_Span :: struct {
    start: int; // byte offsets within the line
    end: int;
    color: Color;
}

// A procedure that colours one line of text by appending spans (unlisted text uses the default colour). Where spans
// overlap, the first one appended wins. It gets the byte offset of the line in the whole text and the
// `Editor_Options.highlight_data` pointer, so a highlighter can look the line up in what it knows of the text.
//
// ```jai,no_run
// paint_comments :: (line: string, line_start: int, data: *void, spans: *[..] Highlight_Span) {
//     if line.count >= 2 && line[0] == #char "/" && line[1] == #char "/" {
//         array_add(spans, .{ 0, line.count, rgb(120, 140, 120) });
//     }
// }
//
// options := Editor_Options.{ highlight = paint_comments };
// ```
Highlight_Proc :: #type (line: string, line_start: int, data: *void, spans: *[..] Highlight_Span);

// A range of the text drawn with a background: search results, diagnostics, matching brackets.
//
// ```jai,no_run
// marks := Text_Mark.[.{ start = 4, end = 9, color = rgb(255, 220, 0, 90) }];
// edit: Text_Edit;
// set_marks(*edit, marks);
// ```
Text_Mark :: struct {
    start: int; // byte offsets in the whole text
    end: int;
    color: Color;
    underline: bool; // a wavy-style underline instead of a background
}

// What a `Line_Mark` draws.
Line_Mark_Kind :: enum {
    DOT; // a round dot in the gutter, left of the line number
    BACKGROUND; // a band across the whole width of the line, the gutter included
}

// A mark on one whole line of an editor, such as a breakpoint or the line a program is stopped on.
// See `set_line_marks`.
//
// ```jai,no_run
// marks := Line_Mark.[.{ line = 2, color = rgb(229, 83, 75) }];
// edit: Text_Edit;
// set_line_marks(*edit, marks);
// ```
Line_Mark :: struct {
    line: int; // counted from 0
    color: Color;
    kind: Line_Mark_Kind;
    id: int; // the caller's own, to tell marks apart after their lines have moved
}

// Runs when the user clicks the gutter of a `text_editor`, with the line (from 0) that was clicked.
//
// ```jai,no_run
// options := Editor_Options.{ line_numbers = true, on_gutter_click = .{ (data: *void, line: int) {}, null } };
// ```
Line_Handler :: struct {
    proc: (data: *void, line: int);
    data: *void;
}

// Options for `text_editor` and `text_field`.
//
// ```jai,no_run
// options := Editor_Options.{ line_numbers = true, tab_width = 2 };
// ```
Editor_Options :: struct {
    font: Font_Id = .MONO;
    size: float; // 0: the theme's code size
    line_numbers: bool;
    highlight: Highlight_Proc;
    highlight_data: *void; // given to `highlight` with each line
    read_only: bool;
    placeholder: string; // shown in an empty field
    grow: float = -1; // share of spare space; -1 takes the widget's own: 1 for an editor, 0 for a field
    tab_width: int = 4;
    on_change: Handler; // runs after the user's typing, pasting or undo changed the text
    on_submit: Handler; // runs when Enter is pressed in a text field
    compact: bool; // a field for a row of a list: a little padding, as tall as the row
    single_line: bool; // behave as a field: Enter submits and line breaks are refused; `text_field` sets it
    on_gutter_click: Line_Handler; // a left click in the gutter, which then does not move the caret
}

// Release the edit: its caret, marks and signals, and its text and history when the text is its own. Freeing a view made
// by `share_text` leaves the shared text alone. Freeing the view that owns a text turns the others into empty edits of
// their own, so the two may be freed in either order.
//
// - edit: the edit to release. It is reset to empty.
//
// ```jai
// edit: Text_Edit;
// set_contents(*edit, "text");
// free(*edit);
// ```
free :: (edit: *Text_Edit) {
    drop_line_widths(edit);
    drop_line_anchors(edit);

    if edit.source {
        stop_watching(text_buffer(edit), edit);
    } else {
        detach_views(edit);
        free_buffer(*edit.buffer);
    }

    free(edit.scope);
    free(edit.composition.data);
    array_free(edit.marks);
    edit.* = .{};
}

// Replace everything with `text` and put the caret at the start. History is cleared.
//
// - edit: the text being edited.
// - text: the new text.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "one\ntwo");
// assert(contents(*edit) == "one\ntwo");
// ```
set_contents :: (edit: *Text_Edit, text: string) {
    defer touch(edit);
    free(edit.composition.data);
    edit.composition = "";
    edit.composing = false;
    set_text(changing(edit), text);
    edit.cursor = 0;
    edit.anchor = 0;
    edit.goal_x = -1;
    edit.scroll_x = 0;
    edit.scroll_y = 0;
}

// Show the text of `owner` in `view` too. The two share the text, its undo history and its version, but each keeps
// its own caret, selection, marks and scroll position. When either one changes the text the other's caret and
// selection move with it, and its widget repaints. Undo and redo from either view act on the shared history.
//
// The view and the owner may be freed in either order (see `free`).
//
// A view whose own text other views show takes them with it: they all show the owner's text afterwards. Sharing with a
// view of `view`'s own text changes nothing. A caret or selection end that falls outside the new text, or inside one of
// its characters, moves back to the nearest place it can be.
//
// - view: the view that shows the shared text. Its own text and undo history are dropped.
// - owner: the view that holds the text, or one that shows it.
//
// ```jai
// owner: Text_Edit;
// view: Text_Edit;
// defer free(*owner);
// defer free(*view);
// set_contents(*owner, "hello world");
// share_text(*view, *owner);
// move_caret(*view, 6);
// move_caret(*owner, 0);
// insert_text(*owner, "oh, ");
// assert(contents(*view) == "oh, hello world");
// assert(view.cursor == 10); // still before "world"
// ```
share_text :: (view: *Text_Edit, owner: *Text_Edit) {
    assert(view != owner, "a Text_Edit cannot share its own text");

    root := owner;

    if root.source root = root.source;

    // `view` owns the text that `owner` shows.
    if root == view return;

    watch_changes(*root.buffer, root, text_changed);

    if view.source {
        stop_watching(text_buffer(view), view);
    } else {
        for views_on(view) move_view(it, root);

        free_buffer(*view.buffer);
    }

    move_view(view, root);

    // Told only now, when none of them is on the dropped text.
    for root.buffer.watchers {
        if it.changed == text_changed touch(cast(*Text_Edit) it.data);
    }
}

// The text a view shows: its own, or the one it shares.
//
// - edit: the view.
//
// ```jai
// owner: Text_Edit;
// view: Text_Edit;
// defer free(*owner);
// defer free(*view);
// share_text(*view, *owner);
// assert(text_buffer(*view) == text_buffer(*owner));
// ```
text_buffer :: (edit: *Text_Edit) -> *Text_Buffer {
    if edit.source return *edit.source.buffer;

    return *edit.buffer;
}

// The view that is making the change being reported to the views of a shared text.
editing: *Text_Edit;

// The text of `edit`, about to be changed through it.
changing :: (edit: *Text_Edit) -> *Text_Buffer {
    editing = edit;

    return text_buffer(edit);
}

// A change to the shared text: keep this view's caret and selection on the same text, and tell its widget.
text_changed :: (data: *void, offset: int, removed: int, inserted: int) {
    edit := cast(*Text_Edit) data;

    edit.cursor = moved_offset(edit.cursor, offset, removed, inserted);
    edit.anchor = moved_offset(edit.anchor, offset, removed, inserted);

    // A view that did not make the change does not scroll to its caret because of it.
    if edit != editing {
        edit.follow_version = text_buffer(edit).version;
        edit.follow_cursor = edit.cursor;
    }

    refresh(edit);
}

// The whole text, as a copy in temporary storage.
//
// - edit: the text being edited.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "abc");
// assert(contents(*edit) == "abc");
// ```
contents :: (edit: *Text_Edit) -> string {
    return buffer_to_string(text_buffer(edit),, temp);
}

// Whether any text is selected.
//
// - edit: the text being edited.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "abc");
// assert(!has_selection(*edit));
// select_all(*edit);
// assert(has_selection(*edit));
// ```
has_selection :: (edit: *Text_Edit) -> bool {
    return edit.cursor != edit.anchor;
}

// The selected range as (start, end) byte offsets.
//
// - edit: the text being edited.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "hello world");
// move_caret(*edit, 6);
// move_caret(*edit, 11, extend = true);
// start, end := selection_range(*edit);
// assert(start == 6 && end == 11);
// ```
selection_range :: (edit: *Text_Edit) -> start: int, end: int {
    return min(edit.cursor, edit.anchor), max(edit.cursor, edit.anchor);
}

// The caret's byte offset. Read inside a binding or a paint procedure it makes that depend on the
// caret, and on nothing else about the text.
//
// - edit: the text being edited.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// edit: Text_Edit;
// defer free(*edit);
// mount(*ui, *edit, (e: *Text_Edit) {
//     label(e, (e: *Text_Edit) -> string {
//         return tprint("at %", caret_of(e));
//     });
// });
// insert_text(*edit, "abc");
// frame(*ui);
// assert(find(*ui, .{ text = "at 3" }) != null);
// ```
caret_of :: (edit: *Text_Edit) -> int {
    watch(edit);
    return get(edit.caret);
}

// The selected range as (start, end), as a tracked read. With nothing selected both are the caret.
//
// - edit: the text being edited.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "hello");
// mount(*ui, *edit, (e: *Text_Edit) {
//     label(e, (e: *Text_Edit) -> string {
//         start, end := selection_of(e);
//         return tprint("% to %", start, end);
//     });
// });
// select_all(*edit);
// frame(*ui);
// assert(find(*ui, .{ text = "0 to 5" }) != null);
// ```
selection_of :: (edit: *Text_Edit) -> start: int, end: int {
    watch(edit);
    span := get(edit.selection);
    return span.start, span.end;
}

// Whether anything is selected, as a tracked read. It does not change while a selection moves.
//
// - edit: the text being edited.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "hello");
// mount(*ui, *edit, (e: *Text_Edit) {
//     label(e, (e: *Text_Edit) -> string {
//         return ifx has_selection_of(e) then "some" else "none";
//     });
// });
// select_all(*edit);
// frame(*ui);
// assert(find(*ui, .{ text = "some" }) != null);
// ```
has_selection_of :: (edit: *Text_Edit) -> bool {
    watch(edit);
    return get(edit.selected);
}

// The selected text, valid until the next edit.
//
// - edit: the text being edited.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "hello world");
// move_caret(*edit, 6);
// move_caret(*edit, 11, extend = true);
// assert(selected_text(*edit) == "world");
// ```
selected_text :: (edit: *Text_Edit) -> string {
    start, end := selection_range(edit);
    return text_range(text_buffer(edit), start, end);
}

// Where the caret is, as a zero-based line and a byte column within it.
//
// - edit: the text being edited.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "ab\ncd");
// move_caret(*edit, 4);
// line, column := caret_position(*edit);
// assert(line == 1 && column == 1);
// ```
caret_position :: (edit: *Text_Edit) -> line: int, column: int {
    line := line_of_offset(text_buffer(edit), edit.cursor);
    return line, edit.cursor - line_start(text_buffer(edit), line);
}

// Put the caret at `offset` (clamped), selecting from the old anchor when `extend` is set.
//
// - edit: the text being edited.
// - offset: the new byte offset.
// - extend: keep the anchor, so the selection grows or shrinks.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "abc");
// move_caret(*edit, 100); // clamped; an offset inside a character goes back to its start
// assert(edit.cursor == 3);
// ```
move_caret :: (edit: *Text_Edit, offset: int, extend: bool = false) {
    defer touch(edit);
    text := contents(edit);
    at := clamp(offset, 0, text.count);
    start := at;

    // Back over at most three continuation bytes (10xxxxxx) to what may lead them.
    while start > 0 && at - start < 3 && start < text.count && text[start] & 0xC0 == 0x80 start -= 1;

    // It holds `at` only when it promises that many bytes; a byte that is no UTF-8 is a character of its own.
    if start < at {
        lead := text[start];
        length := ifx lead >= 0xF0 then 4 else ifx lead >= 0xE0 then 3 else ifx lead >= 0xC0 then 2 else 1;

        if start + length > at at = start;
    }

    edit.cursor = at;
    if !extend edit.anchor = edit.cursor;

    edit.goal_x = -1;
    seal_undo(text_buffer(edit));
}

// Select all the text.
//
// - edit: the text being edited.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "abc");
// select_all(*edit);
// assert(selected_text(*edit) == "abc");
// ```
select_all :: (edit: *Text_Edit) {
    defer touch(edit);
    edit.anchor = 0;
    edit.cursor = text_buffer(edit).length;
    seal_undo(text_buffer(edit));
}

// Replace the selection (or insert at the caret) with `text`.
//
// - edit: the text being edited.
// - text: the text to insert. Line breaks are removed in a single-line edit.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "hello");
// select_all(*edit);
// insert_text(*edit, "bye"); // replaces the selection
// assert(contents(*edit) == "bye");
// ```
insert_text :: (edit: *Text_Edit, text: string) {
    insert_filtered(edit, text, edit.single_line);
}

// Insert `text` in place of the selection, without its line breaks when `single_line`.
insert_filtered :: (edit: *Text_Edit, text: string, single_line: bool) {
    defer touch(edit);
    if !text.count && !has_selection(edit) return;

    start, end := selection_range(edit);
    insertion := text;

    if single_line insertion = without_breaks(text);

    if end > start {
        replace(changing(edit), start, end - start, insertion);
    } else {
        insert(changing(edit), start, insertion);
    }

    edit.cursor = start + insertion.count;
    edit.anchor = edit.cursor;
    edit.goal_x = -1;
    edit.caret_time = 0;
}

// Delete the selection. Returns whether there was one.
//
// - edit: the text being edited.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "hello world");
// move_caret(*edit, 5);
// move_caret(*edit, 11, extend = true);
// assert(delete_selection(*edit));
// assert(contents(*edit) == "hello");
// assert(!delete_selection(*edit));
// ```
delete_selection :: (edit: *Text_Edit) -> bool {
    defer touch(edit);
    if !has_selection(edit) return false;

    start, end := selection_range(edit);

    erase(changing(edit), start, end - start);
    edit.cursor = start;
    edit.anchor = start;
    edit.goal_x = -1;

    return true;
}

// What a movement or deletion covers.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "one two");
// assert(offset_by(*edit, 0, .WORD, 1) == 3);
// assert(offset_by(*edit, 0, .DOCUMENT, 1) == 7);
// ```
Edit_Unit :: enum u8 {
    CHARACTER; // one grapheme cluster
    WORD;
    LINE; // to the start or end of the line
    DOCUMENT;
}

// Offset one `unit` to the left (`direction` -1) or right (1) of `from`.
//
// - edit: the text being edited.
// - from: the byte offset to start from.
// - unit: how far to go.
// - direction: -1 for left, 1 for right.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "ab cd");
// assert(offset_by(*edit, 0, .CHARACTER, 1) == 1);
// assert(offset_by(*edit, 5, .WORD, -1) == 3);
// ```
offset_by :: (edit: *Text_Edit, from: int, unit: Edit_Unit, direction: int) -> int {
    buffer := text_buffer(edit);

    if unit == .DOCUMENT return ifx direction < 0 then 0 else buffer.length;

    line := line_of_offset(buffer, from);
    start := line_start(buffer, line);
    end := line_end(buffer, line);

    if unit == .LINE {
        if direction < 0 {
            // First press goes to the first non-blank, a second to the true start.
            text := line_text(buffer, line);
            blank := 0;

            while blank < text.count && (text.data[blank] == #char " " || text.data[blank] == #char "\t") blank += 1;
            if from > start + blank return start + blank;

            return start;
        }

        return end;
    }

    if direction < 0 {
        if from <= start {
            if line == 0 return 0;
            return line_end(buffer, line - 1);
        }

        text := text_range(buffer, start, end);
        local := from - start;

        if unit == .WORD return start + min(previous_word(text, local), local - 1);

        return start + cluster_before(text, local);
    }

    if from >= end {
        if line + 1 >= line_count(buffer) return buffer.length;
        return line_start(buffer, line + 1);
    }

    text := text_range(buffer, start, end);
    local := from - start;

    if unit == .WORD return start + max(next_word(text, local), local + 1);

    return start + cluster_after(text, local);
}

// Move the caret one `unit` left or right.
//
// - edit: the text being edited.
// - unit: how far to go.
// - direction: -1 for left, 1 for right.
// - extend: keep the anchor, so the selection grows or shrinks.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "one two");
// move_by(*edit, .WORD, 1);
// assert(edit.cursor == 3);
// move_by(*edit, .DOCUMENT, 1, extend = true);
// assert(selected_text(*edit) == " two");
// ```
move_by :: (edit: *Text_Edit, unit: Edit_Unit, direction: int, extend: bool = false) {
    defer touch(edit);

    // With a selection, a plain left or right collapses to that side of it.
    if !extend && has_selection(edit) && unit == .CHARACTER {
        start, end := selection_range(edit);
        move_caret(edit, ifx direction < 0 then start else end);
        return;
    }

    move_caret(edit, offset_by(edit, edit.cursor, unit, direction), extend);
}

// Delete one `unit` before (`direction` -1) or after (1) the caret, or the selection if there is one.
//
// - edit: the text being edited.
// - unit: how much to delete.
// - direction: -1 for before the caret, 1 for after.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "one two");
// move_caret(*edit, 7);
// delete_by(*edit, .WORD, -1);
// assert(contents(*edit) == "one ");
// ```
delete_by :: (edit: *Text_Edit, unit: Edit_Unit, direction: int) {
    defer touch(edit);
    if delete_selection(edit) return;

    target := offset_by(edit, edit.cursor, unit, direction);
    start := min(edit.cursor, target);
    end := max(edit.cursor, target);

    if end == start return;

    erase(changing(edit), start, end - start);
    edit.cursor = start;
    edit.anchor = start;
    edit.goal_x = -1;
}

// Move the caret `lines` lines up (negative) or down, keeping its horizontal position.
//
// - ui: the UI whose text system measures the lines.
// - edit: the text being edited.
// - lines: how many lines to move. Past either end the caret goes to the start or end of the text.
// - style: the style the lines are drawn in.
// - extend: keep the anchor, so the selection grows or shrinks.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "abcd\nef");
// move_caret(*edit, 3);
//
// ui := headless();
// defer free(*ui);
// move_vertically(*ui, *edit, 1, .{});
// line, column := caret_position(*edit);
// assert(line == 1);
// ```
move_vertically :: (ui: *UI_State, edit: *Text_Edit, lines: int, style: Text_Style, extend: bool = false) {
    defer touch(edit);
    buffer := text_buffer(edit);
    line := line_of_offset(buffer, edit.cursor);
    start := line_start(buffer, line);

    if edit.goal_x < 0 {
        edit.goal_x = text_offset_x(*ui.text, line_text(buffer, line), edit.cursor - start, style);
    }

    target := line + lines;

    if target < 0 {
        edit.cursor = 0;
    } else if target >= line_count(buffer) {
        edit.cursor = buffer.length;
    } else {
        text := line_text(buffer, target);
        edit.cursor = line_start(buffer, target) + index_at_x(*ui.text, text, style, edit.goal_x);
    }

    if !extend edit.anchor = edit.cursor;

    seal_undo(text_buffer(edit));
}

// Move the caret one place left (`direction` -1) or right (1) as the line shows it, so in right-to-left
// text left goes forward. Past the end of a line it goes to the next line, past its start to the one
// before. Without `extend`, a selection collapses to the side it is moved toward.
//
// - ui: the UI whose text system measures the lines.
// - edit: the text being edited.
// - direction: -1 for left, 1 for right.
// - style: the font and size the text is drawn with.
// - extend: keep the anchor, so the selection grows or shrinks.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "ab\ncd");
// move_caret(*edit, 2);
//
// ui := headless();
// defer free(*ui);
// move_visually(*ui, *edit, 1, .{});
// assert(edit.cursor == 3); // the start of the next line
// ```
move_visually :: (ui: *UI_State, edit: *Text_Edit, direction: int, style: Text_Style, extend: bool = false) {
    defer touch(edit);
    buffer := text_buffer(edit);

    if !extend && has_selection(edit) {
        start, end := selection_range(edit);
        line := line_of_offset(buffer, start);
        target := ifx direction < 0 then start else end;

        // On one line, the side shown to the left may be either end.
        if line == line_of_offset(buffer, end) {
            text := line_text(buffer, line);
            first := line_start(buffer, line);
            start_x := text_offset_x(*ui.text, text, start - first, style);
            end_x := text_offset_x(*ui.text, text, end - first, style);

            if (end_x < start_x) == (direction < 0) target = end;
            else target = start;
        }

        move_caret(edit, target);

        return;
    }

    line := line_of_offset(buffer, edit.cursor);
    first := line_start(buffer, line);
    text := line_text(buffer, line);
    local := edit.cursor - first;
    offset, moved := caret_step(*ui.text, text, local, style, direction);
    target := first + offset;

    // At the edge of the line: its start leads to the line before, its end to the next.
    if !moved {
        before := local == 0 && (direction < 0 || local != text.count);

        if before && line > 0 target = line_end(buffer, line - 1);
        else if !before && local == text.count && line + 1 < line_count(buffer) target = line_start(buffer, line + 1);
    }

    move_caret(edit, target, extend);
}

// Select the word around `offset`.
//
// - edit: the text being edited.
// - offset: a byte offset in the word.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "hello world");
// select_word_at(*edit, 8);
// assert(selected_text(*edit) == "world");
// ```
select_word_at :: (edit: *Text_Edit, offset: int) {
    defer touch(edit);
    buffer := text_buffer(edit);
    line := line_of_offset(buffer, offset);
    start := line_start(buffer, line);
    text := text_range(buffer, start, line_end(buffer, line));
    local := offset - start;

    from := previous_word(text, min(next_word(text, local), text.count));
    to := next_word(text, from);

    edit.anchor = start + from;
    edit.cursor = start + to;
}

// Select the whole line containing `offset`, including its line break.
//
// - edit: the text being edited.
// - offset: a byte offset in the line.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "one\ntwo\nthree");
// select_line_at(*edit, 5);
// assert(selected_text(*edit) == "two\n");
// ```
select_line_at :: (edit: *Text_Edit, offset: int) {
    defer touch(edit);
    buffer := text_buffer(edit);
    line := line_of_offset(buffer, offset);

    edit.anchor = line_start(buffer, line);
    edit.cursor = ifx line + 1 < line_count(buffer) then line_start(buffer, line + 1) else buffer.length;
}

// Undo the last step and put the caret where it belongs. Returns whether anything changed.
//
// - edit: the text being edited.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// insert_text(*edit, "typed");
// assert(undo_edit(*edit));
// assert(contents(*edit) == "");
// assert(!undo_edit(*edit));
// ```
undo_edit :: (edit: *Text_Edit) -> bool {
    defer touch(edit);
    ok, cursor := undo(changing(edit));
    if ok {
        edit.goal_x = -1;
        edit.cursor = min(cursor, text_buffer(edit).length);
        edit.anchor = edit.cursor;
    }

    return ok;
}

// Redo the last undone step. Returns whether anything changed.
//
// - edit: the text being edited.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// insert_text(*edit, "typed");
// undo_edit(*edit);
// assert(redo_edit(*edit));
// assert(contents(*edit) == "typed");
// ```
redo_edit :: (edit: *Text_Edit) -> bool {
    defer touch(edit);
    ok, cursor := redo(changing(edit));
    if ok {
        edit.goal_x = -1;
        edit.cursor = min(cursor, text_buffer(edit).length);
        edit.anchor = edit.cursor;
    }

    return ok;
}

// Insert a line break, repeating the current line's leading blanks.
//
// - edit: the text being edited.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "    indented");
// move_caret(*edit, 12);
// insert_newline(*edit);
// assert(contents(*edit) == "    indented\n    ");
// ```
insert_newline :: (edit: *Text_Edit) {
    defer touch(edit);
    line := line_of_offset(text_buffer(edit), min(edit.cursor, edit.anchor));
    text := line_text(text_buffer(edit), line);
    blank := 0;

    while blank < text.count && (text.data[blank] == #char " " || text.data[blank] == #char "\t") blank += 1;

    builder: String_Builder;

    append(*builder, "\n");
    append(*builder, string.{ blank, text.data });
    insert_text(edit, builder_to_string(*builder,, temp));
    free_buffers(*builder);
}

// Insert spaces up to the next multiple of `width` columns.
//
// - edit: the text being edited.
// - width: the tab stop spacing in columns.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "ab");
// move_caret(*edit, 2);
// insert_tab(*edit, 4);
// assert(contents(*edit) == "ab  ");
// ```
insert_tab :: (edit: *Text_Edit, width: int) {
    defer touch(edit);
    // The spaces replace a selection, so the stop is counted from its start, in characters.
    from := min(edit.cursor, edit.anchor);
    buffer := text_buffer(edit);
    line := line_of_offset(buffer, from);
    text := line_text(buffer, line);
    offset := from - line_start(buffer, line);
    column := 0;
    at := 0;

    while at < offset {
        at = cluster_after(text, at);
        column += 1;
    }

    count := width - column % max(width, 1);
    spaces := "        ";

    insert_text(edit, string.{ min(count, spaces.count), spaces.data });
}

// What `handle_key` did.
//
// ```jai
// result := Key_Result.{ changed = true };
// assert(result.changed && !result.submitted);
// ```
Key_Result :: struct {
    changed: bool; // the text changed
    submitted: bool; // Enter in a single-line edit
    handled: bool; // the key meant something to the editor
}

// Apply one KEY or TEXT input event to `edit`. `style` is the text style the lines are drawn in
// (vertical movement measures with it); `page_lines` is how many lines a page is.
//
// - ui: the UI, used for measuring and the clipboard.
// - edit: the text being edited.
// - event: the KEY or TEXT event.
// - style: the text style the lines are drawn in, used to measure vertical moves.
// - options: read-only mode and the tab width.
// - page_lines: how many lines Page Up and Page Down move.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// ui := headless();
// defer free(*ui);
//
// event: Input_Event;
// event.kind = .TEXT;
// event.character = #char "h";
// result := handle_key(*ui, *edit, event, .{}, .{}, 10);
// assert(result.changed && contents(*edit) == "h");
// ```
handle_key :: (ui: *UI_State, edit: *Text_Edit, event: Input_Event, style: Text_Style, options: Editor_Options, page_lines: int) -> Key_Result {
    result: Key_Result;
    version := text_buffer(edit).version;
    single := edit.single_line || options.single_line;

    if event.kind == .COMPOSITION {
        result.handled = true;
        if options.read_only return result;

        was_composing := edit.composing;

        free(edit.composition.data);
        edit.composition = "";
        edit.composing = !event.commit && !event.cancel && event.composition.count > 0;

        if event.commit {
            if was_composing begin_group(text_buffer(edit));
            insert_filtered(edit, event.composition, single);
            if was_composing end_group(text_buffer(edit));
        } else if !event.cancel {
            edit.composition = copy_string(event.composition);
            edit.composition_cursor = ifx event.composition_cursor < 0 then edit.composition.count else clamp(event.composition_cursor, 0, edit.composition.count);
        }

        result.changed = text_buffer(edit).version != version;

        return result;
    }

    if edit.composing {
        // Native IMEs consume navigation/confirmation; synthetic Escape cancels too.
        if event.kind == .KEY && event.key == .ESCAPE {
            free(edit.composition.data);
            edit.composition = "";
            edit.composing = false;
        }

        result.handled = true;

        return result;
    }

    if event.kind == .TEXT {
        if options.read_only return result;

        buffer: [4] u8;
        n := Utf8.encode(event.character, buffer.data);

        insert_filtered(edit, string.{ n, buffer.data }, single);
        result.handled = true;
        result.changed = text_buffer(edit).version != version;

        return result;
    }

    mods := event.mods;
    extend := mods.shift;
    mac := OS == .MACOS;
    word := ifx mac then mods.alt else mods.ctrl;
    line_unit := mac && mods.super;
    command := command_held(mods);

    result.handled = true;

    if event.key == {
        case .ARROW_LEFT;
            if line_unit || word move_by(edit, ifx line_unit then Edit_Unit.LINE else .WORD, -1, extend);
            else move_visually(ui, edit, -1, style, extend);
        case .ARROW_RIGHT;
            if line_unit || word move_by(edit, ifx line_unit then Edit_Unit.LINE else .WORD, 1, extend);
            else move_visually(ui, edit, 1, style, extend);
        case .ARROW_UP;
            if mac && mods.super move_by(edit, .DOCUMENT, -1, extend);
            else if single move_by(edit, .DOCUMENT, -1, extend);
            else move_vertically(ui, edit, -1, style, extend);
        case .ARROW_DOWN;
            if mac && mods.super move_by(edit, .DOCUMENT, 1, extend);
            else if single move_by(edit, .DOCUMENT, 1, extend);
            else move_vertically(ui, edit, 1, style, extend);
        case .PAGE_UP;
            move_vertically(ui, edit, -page_lines, style, extend);
        case .PAGE_DOWN;
            move_vertically(ui, edit, page_lines, style, extend);
        case .HOME;
            move_by(edit, ifx mods.ctrl then Edit_Unit.DOCUMENT else Edit_Unit.LINE, -1, extend);
        case .END;
            move_by(edit, ifx mods.ctrl then Edit_Unit.DOCUMENT else Edit_Unit.LINE, 1, extend);
        case .BACKSPACE;
            if options.read_only return result;

            delete_by(edit, ifx line_unit then Edit_Unit.LINE else (ifx word then Edit_Unit.WORD else Edit_Unit.CHARACTER), -1);
        case .DELETE;
            if options.read_only return result;

            delete_by(edit, ifx word then Edit_Unit.WORD else Edit_Unit.CHARACTER, 1);
        case .ENTER;
            if single {
                result.submitted = true;
            } else if !options.read_only {
                insert_newline(edit);
            }
        case .TAB;
            if single || options.read_only {
                result.handled = false;
            } else {
                insert_tab(edit, options.tab_width);
            }
        case .ESCAPE;
            if has_selection(edit) move_caret(edit, edit.cursor);
            else result.handled = false;
        case;
            result.handled = false;

            if command {
                result.handled = true;

                if event.key == {
                    case cast(Key_Code) #char "A"; select_all(edit);
                    case cast(Key_Code) #char "C"; copy_selection(ui, edit);
                    case cast(Key_Code) #char "X"; if !options.read_only cut_selection(ui, edit);
                    case cast(Key_Code) #char "V"; if !options.read_only paste_clipboard(ui, edit, single);
                    case cast(Key_Code) #char "Z"; if !options.read_only step_history(edit, again = mods.shift);
                    case cast(Key_Code) #char "Y"; if !mac && !options.read_only redo_edit(edit);
                    case; result.handled = false;
                }
            }
    }

    result.changed = text_buffer(edit).version != version;

    return result;
}

// Copy the selection to the clipboard.
//
// - ui: the UI whose clipboard hooks and text measuring to use.
// - edit: the text being edited.
//
// ```jai,no_run
// edit: Text_Edit;
// defer free(*edit);
// ui := headless();
// defer free(*ui);
// copy_selection(*ui, *edit); // puts the selection on the clipboard
// ```
copy_selection :: (ui: *UI_State, edit: *Text_Edit) {
    if !has_selection(edit) || !ui.hooks.clipboard_set return;
    ui.hooks.clipboard_set(selected_text(edit));
}

// Copy the selection to the clipboard and delete it.
//
// - ui: the UI whose clipboard hooks and text measuring to use.
// - edit: the text being edited.
//
// ```jai,no_run
// edit: Text_Edit;
// defer free(*edit);
// ui := headless();
// defer free(*ui);
// cut_selection(*ui, *edit); // copies the selection, then deletes it
// ```
cut_selection :: (ui: *UI_State, edit: *Text_Edit) {
    if !has_selection(edit) return;
    copy_selection(ui, edit);
    delete_selection(edit);
}

// Replace the selection with the clipboard's text.
//
// - ui: the UI whose clipboard hooks and text measuring to use.
// - edit: the text being edited.
// - single_line: drop the clipboard's line breaks, as a text field does.
//
// ```jai,no_run
// edit: Text_Edit;
// defer free(*edit);
// ui := headless();
// defer free(*ui);
// paste_clipboard(*ui, *edit); // inserts the clipboard text at the caret
// ```
paste_clipboard :: (ui: *UI_State, edit: *Text_Edit, single_line: bool = false) {
    if !ui.hooks.clipboard_get return;
    text := ui.hooks.clipboard_get();
    if text.count insert_filtered(edit, text, edit.single_line || single_line);
}

// Replace the marks drawn over the text: search results, diagnostics, matching brackets. The editor
// showing `edit` draws them again; nothing else changes.
//
// - edit: the text being edited.
// - marks: the new marks. They are copied.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "find me");
// set_marks(*edit, Text_Mark.[.{ start = 0, end = 4, color = rgb(255, 220, 0, 90) }]);
// assert(edit.marks.count == 1);
// ```
set_marks :: (edit: *Text_Edit, marks: [] Text_Mark) {
    array_reset(*edit.marks);
    for marks array_add(*edit.marks, it);
    touch(edit);
}

// Replace the marks on whole lines: dots in the gutter and bands behind lines. Each mark stays with its
// line's text while lines are inserted or removed above it; `line_marks` says where they are now. A line
// outside the text is moved to the nearest line. An editor with dots has a gutter for them.
//
// - edit: the view to mark; views that share a text keep their own marks.
// - marks: the new marks. They are copied.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "one\ntwo");
// set_line_marks(*edit, Line_Mark.[.{ line = 1, color = rgb(229, 83, 75) }]);
// insert_text(*edit, "zero\n");
// assert(line_marks(*edit)[0].line == 2);
// ```
set_line_marks :: (edit: *Text_Edit, marks: [] Line_Mark) {
    if !marks.count {
        drop_line_anchors(edit);
        touch(edit);
        return;
    }

    buffer := text_buffer(edit);
    anchors := edit.line_anchors;

    if !anchors {
        anchors = New(Line_Anchors);
        anchors.buffer = buffer;
        edit.line_anchors = anchors;
        watch_changes(buffer, anchors, line_anchors_changed);
    }

    array_reset(*anchors.list);

    for marks {
        line := clamp(it.line, 0, line_count(buffer) - 1);
        array_add(*anchors.list, .{ text_start(buffer, line), it.color, it.kind, it.id });
    }

    touch(edit);
}

// The marks set by `set_line_marks`, on the lines they are on now.
//
// - edit: the view that was marked.
// - returns: the marks, in temporary storage, in the order they were given.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "one\ntwo");
// set_line_marks(*edit, Line_Mark.[.{ line = 5, color = rgb(1, 2, 3), kind = .BACKGROUND }]);
// assert(line_marks(*edit)[0].line == 1);
// ```
line_marks :: (edit: *Text_Edit) -> [] Line_Mark {
    marks: [..] Line_Mark;
    marks.allocator = temp;

    if edit.line_anchors {
        for edit.line_anchors.list {
            array_add(*marks, .{ line_of_offset(edit.line_anchors.buffer, it.offset), it.color, it.kind, it.id });
        }
    }

    return marks;
}

// A multi-line text editor over `edit`: line numbers, selection, scrolling, undo and the clipboard.
// It fills the space it is given. The text lives in `edit`, which the app owns; the editor repaints
// when `edit` changes and its handlers `on_change` and `on_submit` run after the user's edits.
// Several editors may show one `Text_Edit`; they share its caret, selection and scroll position.
//
// - edit: the text being edited. It must outlive the editor's node.
// - options: font, size, line numbers, highlighting, read-only mode, tab width and handlers.
//
// ```jai
// doc: Text_Edit;
// defer free(*doc);
// set_contents(*doc, "first line\nsecond line");
// ui := headless();
// defer free(*ui);
// mount(*ui, *doc, (e: *Text_Edit) {
//     for column() {
//         text_editor(e, .{ line_numbers = true });
//     }
// });
// frame(*ui);
// assert(find_role(*ui, .TEXT_EDITOR) != null);
// ```
text_editor :: (edit: *Text_Edit, options: Editor_Options = .{}) -> *Node {
    return edit_widget(edit, options, .TEXT_EDITOR);
}

// A single-line text field over `edit`. `on_change` runs after the user changed the text and
// `on_submit` when Enter is pressed.
//
// - edit: the text being edited. It must outlive the field's node.
// - options: placeholder, size, read-only mode, grow and handlers. The font is always the sans one,
//   with no line numbers. A field is as wide as its minimum unless `grow` is set.
//
// ```jai
// name: Text_Edit;
// defer free(*name);
// ui := headless();
// defer free(*ui);
// mount(*ui, *name, (e: *Text_Edit) {
//     for column() {
//         text_field(e, .{ placeholder = "Your name" });
//     }
// });
// frame(*ui);
// click(*ui, find_role(*ui, .TEXT_FIELD));
// frame(*ui);
// send_text(*ui, "Ada");
// frame(*ui);
// assert(contents(*name) == "Ada");
// ```
text_field :: (edit: *Text_Edit, options: Editor_Options = .{}) -> *Node {
    opts := options;
    opts.single_line = true;
    opts.font = .SANS;
    opts.line_numbers = false;

    return edit_widget(edit, opts, .TEXT_FIELD);
}

// The visible rows of an editor as (first line, last line, line height), from its last layout.
//
// - ui: the UI whose text system measures the lines.
// - edit: the text being edited.
// - node: the editor's node, whose height says how much fits.
// - options: the editor's font and size.
//
// ```jai,no_run
// edit: Text_Edit;
// defer free(*edit);
// ui := headless();
// defer free(*ui);
// node := find_role(*ui, .TEXT_EDITOR);
// first, last, line_height := visible_lines(*ui, *edit, node, .{});
// ```
visible_lines :: (ui: *UI_State, edit: *Text_Edit, node: *Node, options: Editor_Options) -> first: int, last: int, line_height: float {
    style := editor_text_style(ui, options);
    line_height := font_metrics(*ui.text, style.font, style.size).line_height;
    first := max(cast(int) (edit.scroll_y / line_height), 0);
    last := min(cast(int) ((edit.scroll_y + node.rect.h) / line_height), line_count(text_buffer(edit)) - 1);

    return first, last, line_height;
}

// A popup anchored at the caret of `edit`: hover text, a completion list. It opens below the caret and flips above it when
// there is no room under it, and it stays where it opened (close it when the caret moves). The caret is where it was last
// painted, so open it after a frame has shown the editor.
//
// - ui: the UI to open it in.
// - edit: the text whose caret it hangs from; it must be shown by a `text_editor`.
// - data: passed to `build`. It must outlive the popup.
// - build: declares the popup's widgets.
// - options: dismissal; placement is always at the caret.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "one\ntwo");
// mount(*ui, *edit, (e: *Text_Edit) {
//     text_editor(e);
// });
// frame(*ui);
// shown := caret_popup(*ui, *edit, *ui, (u: *UI_State) {
//     label("a hint");
// });
// frame(*ui);
// assert(is_open(shown) && find_label(*ui, "a hint").rect.y >= edit.caret_rect.y + edit.caret_rect.h);
// ```
caret_popup :: (ui: *UI_State, edit: *Text_Edit, data: *$D, build: (*D), options: Popup_Options = .{}) -> Popup {
    opened := options;

    opened.placement = .BELOW;

    return popup(ui, edit.caret_rect, data, build, opened);
}

// The byte offset of the text under a point of a `text_editor`, and whether the point is over text: inside the widget, right of
// the line numbers and not past the end of its line. Hover popups use it to find the word under the pointer.
//
// - ui: the UI the editor is shown in.
// - node: the node `text_editor` made.
// - x: the horizontal position in window points.
// - y: the vertical position in window points.
//
// ```jai
// ui := headless(.{ width = 300, height = 100, system_fonts = true });
// defer free(*ui);
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "hello world");
// mount(*ui, *edit, (e: *Text_Edit) {
//     text_editor(e);
// });
// frame(*ui);
// node := find_role(*ui, .TEXT_EDITOR);
// at := text_range_rect(*ui, node, 6, 11);
// offset, over := text_offset_at(*ui, node, at.x + at.w / 2, at.y + at.h / 2);
// assert(over && offset >= 6 && offset <= 11);
// _, past := text_offset_at(*ui, node, 290, at.y + 2);
// assert(!past);
// ```
text_offset_at :: (ui: *UI_State, node: *Node, x: float, y: float) -> offset: int, over_text: bool {
    push_ui(ui);
    defer pop_ui();

    data := cast(*Editor_Data) node.paint_data;
    edit := data.edit;
    style := editor_text_style(ui, data.options);
    metrics := font_metrics(*ui.text, style.font, style.size);
    inner, gutter := editor_inner(ui, data, node);

    text_x := x - inner.x - gutter + edit.scroll_x;
    text_y := y - inner.y + edit.scroll_y;
    line := clamp(cast(int) floor(text_y / metrics.line_height), 0, line_count(text_buffer(edit)) - 1);
    text := line_text(text_buffer(edit), line);
    offset := line_start(text_buffer(edit), line) + index_at_x(*ui.text, text, style, text_x);

    over := contains(node.rect, x, y) && x >= inner.x + gutter && text_y >= 0 && text_x >= 0 && text_x <= text_width(*ui.text, text, style);

    return offset, over;
}

// Where bytes `start` to `end` of one line of a `text_editor` are drawn, in window points; the rectangle of a word for a popup
// to hang from. A range over several lines gives the first line's part.
//
// ```jai
// ui := headless(.{ width = 300, height = 100, system_fonts = true });
// defer free(*ui);
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "one\ntwo");
// mount(*ui, *edit, (e: *Text_Edit) {
//     text_editor(e);
// });
// frame(*ui);
// first := text_range_rect(*ui, find_role(*ui, .TEXT_EDITOR), 0, 3);
// second := text_range_rect(*ui, find_role(*ui, .TEXT_EDITOR), 4, 7);
// assert(first.w > 0 && second.y > first.y);
// ```
text_range_rect :: (ui: *UI_State, node: *Node, start: int, end: int) -> UI_Rect {
    push_ui(ui);
    defer pop_ui();

    data := cast(*Editor_Data) node.paint_data;
    edit := data.edit;
    style := editor_text_style(ui, data.options);
    metrics := font_metrics(*ui.text, style.font, style.size);
    inner, gutter := editor_inner(ui, data, node);

    line := line_of_offset(text_buffer(edit), start);
    ls := line_start(text_buffer(edit), line);
    text := line_text(text_buffer(edit), line);
    last := min(end, ls + text.count);
    left := text_offset_x(*ui.text, text, start - ls, style);
    right := text_offset_x(*ui.text, text, max(last - ls, start - ls), style);

    return .{ inner.x + gutter - edit.scroll_x + left, inner.y + line * metrics.line_height - edit.scroll_y, right - left, metrics.line_height };
}

#scope_module

// The end of the grapheme cluster at `at`. A byte that is no UTF-8 is a cluster of its own.
cluster_after :: (text: string, at: int) -> int {
    end := next_grapheme(text, at);

    return max(end, min(at + 1, text.count));
}

// The start of the grapheme cluster before `at`.
cluster_before :: (text: string, at: int) -> int {
    start, error := previous_grapheme(text, at);

    if error.kind == .NONE return start;

    // Backing up past bytes that are no UTF-8 cannot tell where clusters start: walk there from the front.
    next := 0;

    while next < at {
        start = next;
        next = cluster_after(text, next);
    }

    return start;
}

// Undo, or redo `again`.
step_history :: (edit: *Text_Edit, again: bool) {
    if again redo_edit(edit);
    else undo_edit(edit);
}

// Point `view` at the text `root` owns.
move_view :: (view: *Text_Edit, root: *Text_Edit) {
    drop_line_widths(view);
    drop_line_anchors(view);
    view.source = root;
    view.cursor = character_start(*root.buffer, view.cursor);
    view.anchor = character_start(*root.buffer, view.anchor);
    view.goal_x = -1;

    watch_changes(*root.buffer, view, text_changed);
}

// `offset` kept inside the text and moved back off the middle of a UTF-8 character.
character_start :: (buffer: *Text_Buffer, offset: int) -> int {
    at := clamp(offset, 0, buffer.length);

    while at > 0 && at < buffer.length && byte_at(buffer, at) & 0xC0 == 0x80 at -= 1;

    return at;
}

// The views that show the text of `owner`, which is about to be freed, go on with an empty text of their own.
detach_views :: (owner: *Text_Edit) {
    for view: views_on(owner) {
        drop_line_widths(view);
        drop_line_anchors(view);
        view.source = null;
        view.cursor = 0;
        view.anchor = 0;
        touch(view);
    }
}

// The views that show the text `owner` holds, besides `owner`, in temporary storage: a copy, because a view that
// leaves the text changes the list of its watchers.
views_on :: (owner: *Text_Edit) -> [] *Text_Edit {
    views: [..] *Text_Edit;

    views.allocator = temp;

    for owner.buffer.watchers {
        if it.changed == text_changed && it.data != owner array_add(*views, cast(*Text_Edit) it.data);
    }

    return views;
}

Editor_Data :: struct {
    edit: *Text_Edit;
    options: Editor_Options;
    field: bool;
    blink: *Signal(int);
    bar_rev: *Signal(int); // the scrollbars changed: drawn again, and timed while they fade
    bars: [2] Scrollbar; // vertical, horizontal
    watch_until: float64; // keep checking for a scroll until this time
}

// Tell the editor showing `edit`, if any, that it changed.
touch :: (edit: *Text_Edit) {
    refresh(edit);
}

// Tell the widgets of `edit` what its text, caret and selection are now.
refresh :: (edit: *Text_Edit) {
    if !edit.scope return;

    start, end := selection_range(edit);

    set(edit.revision, peek(edit.revision) + 1);
    set(edit.caret, edit.cursor);
    set(edit.selection, .{ start, end });
    set(edit.selected, start != end);
}

// Make the signals of `edit` if they do not exist. They live in their own scope under the reactive
// that is current, so any number of widgets and readers share them, and they are released when
// that reactive is, or when `edit` is.
watch :: (edit: *Text_Edit) {
    r := context.reactive;

    assert(r != null, "a Text_Edit is watched from inside a UI: call push_ui or mount first");

    if edit.scope {
        assert(edit.scope.reactive == r, "a Text_Edit can be shown by one UI at a time");
        return;
    }

    start, end := selection_range(edit);

    edit.scope = create_root_scope();
    push_scope(edit.scope);
    on_cleanup(edit, (edit: *Text_Edit) {
        edit.scope = null;
        edit.revision = null;
        edit.caret = null;
        edit.selection = null;
        edit.selected = null;
    });
    edit.revision = signal(0);
    edit.caret = signal(edit.cursor);
    edit.selection = signal(Selection_Span.{ start, end });
    edit.selected = signal(start != end);
    pop_scope();
}

editor_text_style :: (ui: *UI_State, options: Editor_Options) -> Text_Style {
    t := theme();
    size := options.size;
    if size == 0 size = ifx options.font == .MONO then t.mono_size else t.font_size;
    return .{ font = options.font, size = size, color = t.text };
}

edit_widget :: (edit: *Text_Edit, options: Editor_Options, role: Node_Role) -> *Node {
    watch(edit);

    node := widget(.LEAF, role, .{});
    node.focusable = true;
    node.pointer = true;
    node.cursor = .TEXT;
    node.paint = editor_paint;

    data := scoped_new(Editor_Data);
    data.edit = edit;
    data.options = options;
    data.field = role == .TEXT_FIELD;
    data.blink = signal(0);
    data.bar_rev = signal(0);

    node.paint_data = data;
    node.on_input = .{ editor_input, data };
    node.takes_wheel = !data.field;
    node.wants_hover = !data.field;

    bind(node, data, editor_look);
    bind(node, data, editor_value);
    bind(node, data, editor_blink);
    if !data.field bind(node, data, editor_bars);

    return node;
}

// The layout and colours that follow the theme.
editor_look :: (data: *Editor_Data, node: *Node) {
    ui := node.ui;
    t := theme();
    style := editor_text_style(ui, data.options);
    metrics := font_metrics(*ui.text, style.font, style.size);

    node.line_height = metrics.line_height;

    // A field has the shared input look, with its ring while it is being edited.
    layout: Node_Style;

    if data.field {
        node.animated = true;
        layout = input_appearance(node, editing = true);
        layout.padding_x = t.padding;
        pad := ifx data.options.compact then 3.0 else t.field_padding;

        layout.padding_y = pad;
        layout.height = metrics.line_height + 2 * pad;
        layout.min_width = FIELD_MIN_WIDTH;
    } else {
        layout.background = t.editor_surface;
    }

    layout.grow = data.options.grow;
    if layout.grow < 0 layout.grow = ifx data.field then 0.0 else 1.0;

    layout.clip = true;

    set_style(node, layout);
}

editor_value :: (data: *Editor_Data, node: *Node) {
    get(data.edit.revision);

    set_value(node, ifx data.field then contents(data.edit) else "");
    set_label(node, data.options.placeholder);
}

// While focused, tick once per blink period so the caret is painted in the right phase.
editor_blink :: (data: *Editor_Data, node: *Node) {
    if !interaction_of(node).focused return;

    get(data.blink);

    after(CARET_BLINK_SECONDS, handler(data, (data: *Editor_Data) {
        set(data.blink, peek(data.blink) + 1);
    }));
}

editor_inner :: (ui: *UI_State, data: *Editor_Data, node: *Node) -> inner: UI_Rect, gutter: float {
    t := theme();
    style := editor_text_style(ui, data.options);
    inner := node.rect;

    if data.field {
        inner = .{ inner.x + t.padding, inner.y + t.field_padding, max(inner.w - 2 * t.padding, 0), max(inner.h - 2 * t.field_padding, 0) };
    }

    return inner, editor_gutter(ui, data.edit, data.options, style);
}

// The width of one line of an editor's text.
Line_Width :: struct {
    width: float = -1; // -1 until measured
    shaped: bool; // `width` is the shaped line's; otherwise the sum of its characters' advances
}

// The widths of the lines of one edit's text, kept in step with the text so that typing measures only the changed line.
// The marks of `set_line_marks`, each held at the first byte of its line that is not a blank. The block
// is the watcher's `data`, so it stays put however the `Text_Edit` is moved.
Line_Anchors :: struct {
    buffer: *Text_Buffer;
    list: [..] Line_Anchor;
}

Line_Anchor :: struct {
    offset: int;
    color: Color;
    kind: Line_Mark_Kind;
    id: int;
}

// The offset of the first byte of `line` that is not a space or a tab, or of the line's end.
text_start :: (buffer: *Text_Buffer, line: int) -> int {
    at := line_start(buffer, line);
    end := line_end(buffer, line);

    while at < end && (byte_at(buffer, at) == #char " " || byte_at(buffer, at) == #char "\t") at += 1;

    return at;
}

line_anchors_changed :: (data: *void, offset: int, removed: int, inserted: int) {
    anchors := cast(*Line_Anchors) data;

    for *anchors.list {
        // A line break typed right before the text pushes the mark down with it.
        if it.offset >= offset + removed it.offset += inserted - removed;
        else if it.offset > offset it.offset = offset;
    }
}

drop_line_anchors :: (edit: *Text_Edit) {
    anchors := edit.line_anchors;

    if !anchors return;

    stop_watching(anchors.buffer, anchors);
    array_free(anchors.list);
    free(anchors);
    edit.line_anchors = null;
}

// It has its own block, which a text's watcher list can point at however the `Text_Edit` is moved.
Line_Widths :: struct {
    buffer: *Text_Buffer;
    lines: [..] Line_Width;
    font: Font_Id;
    size: float;
    widest: float;
    unmeasured: bool; // some line has no width
    stale: bool; // `widest` is to be found again
}

line_widths_changed :: (data: *void, offset: int, removed: int, inserted: int) {
    cache := cast(*Line_Widths) data;
    first := line_of_offset(cache.buffer, offset);
    now := line_of_offset(cache.buffer, offset + inserted) - first + 1;
    was := now - (line_count(cache.buffer) - cache.lines.count);
    count := cache.lines.count - was + now;

    // Move the lines after the change to where they are now.
    if now > was {
        array_resize(*cache.lines, count);

        for < first + now..count - 1 cache.lines[it] = cache.lines[it - now + was];
    } else if now < was {
        for first + now..count - 1 cache.lines[it] = cache.lines[it + was - now];

        cache.lines.count = count;
    }

    for first..first + now - 1 cache.lines[it] = .{};

    cache.unmeasured = true;
    cache.stale = true;
}

drop_line_widths :: (edit: *Text_Edit) {
    if !edit.widths return;

    stop_watching(text_buffer(edit), edit.widths);
    array_free(edit.widths.lines);
    free(edit.widths);
    edit.widths = null;
}

// Give each line without a width the sum of its characters' advances: close to the shaped width, and much cheaper for
// the lines that are never shown.
estimate_line_widths :: (ui: *UI_State, cache: *Line_Widths, style: Text_Style) {
    first := -1;
    last := -1;

    for cache.lines {
        if it.width >= 0 continue;
        if first < 0 first = it_index;

        last = it_index;
    }

    cache.unmeasured = false;

    if first < 0 return;

    ascii: [128] float;

    for *ascii it.* = -1;

    // One copy of the whole stretch: fetching it line by line searches the buffer's pieces once per line.
    start := line_start(cache.buffer, first);
    text := text_range(cache.buffer, start, line_end(cache.buffer, last));
    at := 0;

    for line: first..last {
        next := ifx line < last then line_start(cache.buffer, line + 1) - start else text.count;

        if cache.lines[line].width < 0 {
            width := 0.0;
            i := at;

            while i < next {
                code: u32 = text[i];
                size := 1;

                if code >= 128 code, size = decode_at(text, i);

                i += size;

                if code == #char "\n" || code == #char "\r" continue;

                if code < 128 {
                    if ascii[code] < 0 ascii[code] = glyph_advance(*ui.text, code, style);

                    width += ascii[code];
                } else {
                    width += glyph_advance(*ui.text, code, style);
                }
            }

            cache.lines[line].width = width;
        }

        at = next;
    }
}

// The width of the widest line of `edit` in `style`. Lines `first` to `last`, the ones on show, are measured as they
// are drawn; the others by their characters' advances, once until they change.
editor_text_width :: (ui: *UI_State, edit: *Text_Edit, style: Text_Style, first: int, last: int) -> float {
    buffer := text_buffer(edit);
    cache := edit.widths;

    if !cache {
        cache = New(Line_Widths);
        cache.buffer = buffer;
        edit.widths = cache;
        watch_changes(buffer, cache, line_widths_changed);
    }

    if cache.lines.count != line_count(buffer) || cache.font != style.font || abs(cache.size - style.size) >= 0.001 {
        cache.font = style.font;
        cache.size = style.size;
        array_reset_keeping_memory(*cache.lines);
        array_resize(*cache.lines, line_count(buffer));

        for *cache.lines it.* = .{};

        cache.unmeasured = true;
        cache.stale = true;
    }

    if cache.unmeasured estimate_line_widths(ui, cache, style);

    for line: max(first, 0)..min(last, cache.lines.count - 1) {
        entry := *cache.lines[line];

        if entry.shaped continue;

        entry.width = text_width(*ui.text, line_text(buffer, line), style);
        entry.shaped = true;
        cache.stale = true;
    }

    if cache.stale {
        cache.widest = 0;

        for cache.lines cache.widest = max(cache.widest, it.width);

        cache.stale = false;
    }

    return cache.widest;
}

// The size of everything an editor scrolls through, in a view `view_height` high: the width of the gutter and the widest
// line, and the height of all lines.
editor_content :: (ui: *UI_State, edit: *Text_Edit, gutter: float, style: Text_Style, metrics: Font_Metrics, view_height: float) -> width: float, height: float {
    first := cast(int) (edit.scroll_y / metrics.line_height);
    last := cast(int) ((edit.scroll_y + view_height) / metrics.line_height);

    return gutter + editor_text_width(ui, edit, style, first, last) + SCROLL_MARGIN, line_count(text_buffer(edit)) * metrics.line_height;
}

// The two scrollbars of an editor over `inner`, the vertical one first. The vertical bar leaves the corner free when the
// horizontal one shows.
editor_bar_rects :: (data: *Editor_Data, inner: UI_Rect, content_w: float, content_h: float) -> vertical: Scrollbar_Rects, horizontal: Scrollbar_Rects {
    return scrollbar_pair_rects(*data.bars, inner, content_w, content_h, data.edit.scroll_x, data.edit.scroll_y);
}

// Show the scrollbars again and keep them timed for a while: a key or the wheel may be about to scroll.
editor_watch_scroll :: (ui: *UI_State, data: *Editor_Data) {
    data.watch_until = ui.now + 0.5;
    set(data.bar_rev, peek(data.bar_rev) + 1);
}

// Presses, drags and hovering on the scrollbars. Returns whether the event was theirs, so the text does not see it.
editor_bar_input :: (ui: *UI_State, data: *Editor_Data, event: Input_Event, inner: UI_Rect, gutter: float, style: Text_Style, metrics: Font_Metrics) -> bool {
    edit := data.edit;

    // Only the pointer meets the bars. Measuring the longest line for each key would shape it again for every
    // character typed.
    if event.kind != .MOUSE_DOWN && event.kind != .MOUSE_MOVE && event.kind != .MOUSE_UP return false;

    content_w, content_h := editor_content(ui, edit, gutter, style, metrics, inner.h);
    vertical, horizontal := editor_bar_rects(data, inner, content_w, content_h);
    x := ui.input.mouse_x;
    y := ui.input.mouse_y;

    if event.kind == {
        case .MOUSE_DOWN;
            if event.button != .LEFT return false;

            page_y := max(inner.h - metrics.line_height, metrics.line_height);
            page_x := max(inner.w - gutter, 1.0);
            taken := scrollbar_press(*data.bars[0], vertical, true, x, y, content_h, inner.h, page_y, *edit.scroll_y) || scrollbar_press(*data.bars[1], horizontal, false, x, y, content_w, inner.w, page_x, *edit.scroll_x);

            if !taken return false;

            edit.dragging = false;
            for *data.bars scrollbar_wake(it, ui.now);

            editor_watch_scroll(ui, data);
            touch(edit);

            return true;
        case .MOUSE_MOVE;
            if scrollbar_pair_drag(*data.bars, vertical, horizontal, x, y, inner, content_w, content_h, ui.now, *edit.scroll_x, *edit.scroll_y) {
                // a held thumb moved the view
            } else if !ui.input.mouse_down {
                hot_v := scrollbar_part(vertical, true, x, y) != .NONE;
                hot_h := scrollbar_part(horizontal, false, x, y) != .NONE;

                if hot_v != data.bars[0].hot || hot_h != data.bars[1].hot set(data.bar_rev, peek(data.bar_rev) + 1);

                return false;
            } else {
                return false;
            }

            editor_watch_scroll(ui, data);
            touch(edit);

            return true;
        case .MOUSE_UP;
            released := data.bars[0].dragging || data.bars[1].dragging;

            for *data.bars it.dragging = false;
            if released set(data.bar_rev, peek(data.bar_rev) + 1);

            return released;
        case;
            return false;
    }
}

// Draws the scrollbars over the text, and a tick on the vertical one for each diagnostic.
editor_draw_bars :: (ui: *UI_State, data: *Editor_Data, node: *Node, inner: UI_Rect, gutter: float, style: Text_Style, metrics: Font_Metrics) {
    edit := data.edit;
    content_w, content_h := editor_content(ui, edit, gutter, style, metrics, inner.h);
    hovered := interaction_of(node).hovered;
    offsets := float.[edit.scroll_y, edit.scroll_x];

    // Pass one finds which bar the pointer is on; the thickness it was given decides the strip, so look again with it.
    vertical, horizontal := editor_bar_rects(data, inner, content_w, content_h);

    data.bars[0].hot = hovered && scrollbar_part(vertical, true, ui.input.mouse_x, ui.input.mouse_y) != .NONE;
    data.bars[1].hot = hovered && scrollbar_part(horizontal, false, ui.input.mouse_x, ui.input.mouse_y) != .NONE;
    vertical, horizontal = editor_bar_rects(data, inner, content_w, content_h);

    for *bar, i: data.bars {
        if abs(offsets[i] - bar.seen) > 0.001 {
            bar.seen = offsets[i];
            scrollbar_wake(bar, ui.now);
        }

        if bar.hot || bar.dragging scrollbar_wake(bar, ui.now);
    }

    if vertical.shown {
        along := vertical.track.h - 2 * SCROLLBAR_END;
        edge := inner.x + inner.w - SCROLLBAR_MARGIN - 3;
        last := -1000.0;

        // Diagnostics stay on the bar when it has faded: they are the reason to look at it.
        for mark: edit.marks {
            if !mark.underline continue;

            y := vertical.track.y + SCROLLBAR_END + along * line_of_offset(text_buffer(edit), mark.start) * metrics.line_height / content_h;
            if y - last < 2 continue;

            last = y;
            color := mark.color;
            color.a = 1;
            draw_rect(ui, .{ edge, y, 3, 2 }, color);
        }
    }

    draw_scrollbar(ui, vertical, data.bars[0].hot, scrollbar_strength(*data.bars[0], ui.now));
    draw_scrollbar(ui, horizontal, data.bars[1].hot, scrollbar_strength(*data.bars[1], ui.now));
}

// While a scrollbar is showing or fading, or a scroll may be coming, draw again every few frames; then stop.
editor_bars :: (data: *Editor_Data, node: *Node) {
    ui := node.ui;

    get(data.bar_rev);

    live := max(data.watch_until, max(scrollbar_done(*data.bars[0]), scrollbar_done(*data.bars[1])));
    if data.bars[0].hot || data.bars[1].hot || data.bars[0].dragging || data.bars[1].dragging live = ui.now + 1;

    if ui.now >= live return;

    after(0.033, handler(data, (data: *Editor_Data) {
        set(data.bar_rev, peek(data.bar_rev) + 1);
    }));
}

editor_input :: (raw: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    data := cast(*Editor_Data) raw;
    edit := data.edit;
    options := data.options;
    style := editor_text_style(ui, options);
    metrics := font_metrics(*ui.text, style.font, style.size);
    inner, gutter := editor_inner(ui, data, node);

    if !data.field {
        if editor_bar_input(ui, data, event, inner, gutter, style, metrics) return;
        if event.kind == .KEY || event.kind == .TEXT || event.kind == .COMMAND editor_watch_scroll(ui, data);
    }

    if event.kind == {
        case .KEY; #through;
        case .TEXT; #through;
        case .COMMAND; #through;
        case .COMPOSITION;
            page_lines := max(cast(int) (inner.h / metrics.line_height) - 1, 1);
            result := handle_key(ui, edit, event, style, options, page_lines);

            if result.handled edit.caret_time = ui.now;

            touch(edit);

            if result.changed && options.on_change.proc options.on_change.proc(options.on_change.data);
            if result.submitted && options.on_submit.proc options.on_submit.proc(options.on_submit.data);
        case .MOUSE_DOWN; #through;
        case .MOUSE_MOVE;
            // The gutter is not the text: a click on it goes to the handler.
            if options.on_gutter_click.proc && !data.field && ui.input.mouse_x < inner.x + gutter && !edit.dragging {
                line := cast(int) floor((ui.input.mouse_y - inner.y + edit.scroll_y) / metrics.line_height);

                if event.kind == .MOUSE_DOWN && event.button == .LEFT && line >= 0 && line < line_count(text_buffer(edit)) {
                    options.on_gutter_click.proc(options.on_gutter_click.data, line);
                }

                return;
            }

            text_x := ui.input.mouse_x - inner.x - gutter + edit.scroll_x;
            text_y := ui.input.mouse_y - inner.y + edit.scroll_y;
            line := clamp(cast(int) floor(text_y / metrics.line_height), 0, line_count(text_buffer(edit)) - 1);
            offset := line_start(text_buffer(edit), line) + index_at_x(*ui.text, line_text(text_buffer(edit), line), style, text_x);

            if event.kind == .MOUSE_DOWN {
                edit.dragging = true;

                if ui.click_count >= 3 {
                    select_line_at(edit, offset);
                } else if ui.click_count == 2 {
                    select_word_at(edit, offset);
                } else {
                    move_caret(edit, offset, event.mods.shift);
                }
            } else if edit.dragging && ui.click_count == 1 {
                edit.cursor = offset;
                edit.goal_x = -1;
            }

            edit.caret_time = ui.now;
            touch(edit);
        case .MOUSE_UP;
            edit.dragging = false;
        case .SCROLL;
            if !data.field {
                content_w, content_h := editor_content(ui, edit, gutter, style, metrics, inner.h);

                edit.scroll_y = clamp(edit.scroll_y + event.dy, 0, max(content_h - inner.h, 0));
                edit.scroll_x = clamp(edit.scroll_x + event.dx, 0, max(content_w - inner.w, 0));
                editor_watch_scroll(ui, data);
                touch(edit);
            }
        case .KEY_UP; // only for a node that asks for it with `wants_key_up`
        case .FOCUS_LOST;
            if edit.composing {
                free(edit.composition.data);
                edit.composition = "";
                edit.composing = false;
            }

            ui.ime_active = false;
            touch(edit);
    }
}

// The room for the dots of a gutter: see `set_line_marks`.
dot_column :: (ui: *UI_State, edit: *Text_Edit, options: Editor_Options, style: Text_Style) -> float {
    wanted := options.on_gutter_click.proc != null;

    if !wanted && edit.line_anchors {
        for edit.line_anchors.list if it.kind == .DOT wanted = true;
    }

    if !wanted return 0;

    return font_metrics(*ui.text, style.font, style.size).line_height * 0.8;
}

editor_gutter :: (ui: *UI_State, edit: *Text_Edit, options: Editor_Options, style: Text_Style) -> float {
    if !options.line_numbers return dot_column(ui, edit, options, style);

    digits := 2;
    lines := line_count(text_buffer(edit));

    while lines >= 100 {
        lines /= 10;
        digits += 1;
    }

    return dot_column(ui, edit, options, style) + digits * glyph_advance(*ui.text, #char "0", style) + GUTTER_PADDING;
}

keep_caret_visible :: (ui: *UI_State, edit: *Text_Edit, inner: UI_Rect, gutter: float, style: Text_Style, metrics: Font_Metrics, field: bool) {
    if inner.w <= 0 || inner.h <= 0 return;

    line := line_of_offset(text_buffer(edit), edit.cursor);
    top := line * metrics.line_height;
    view_h := inner.h;

    max_y := max(line_count(text_buffer(edit)) * metrics.line_height - view_h, 0);

    // Follow the caret only when it or the text moved, so wheel scrolling is not undone.
    if edit.follow_version == text_buffer(edit).version && edit.follow_cursor == edit.cursor {
        edit.scroll_y = clamp(edit.scroll_y, 0, max_y);
        return;
    }

    edit.follow_version = text_buffer(edit).version;
    edit.follow_cursor = edit.cursor;

    if top < edit.scroll_y edit.scroll_y = top;
    if top + metrics.line_height > edit.scroll_y + view_h edit.scroll_y = top + metrics.line_height - view_h;

    x := text_offset_x(*ui.text, line_text(text_buffer(edit), line), edit.cursor - line_start(text_buffer(edit), line), style);
    view_w := inner.w - gutter - 8;

    if x < edit.scroll_x edit.scroll_x = max(x - SCROLL_MARGIN, 0);
    if x > edit.scroll_x + view_w edit.scroll_x = x - view_w + SCROLL_MARGIN;

    edit.scroll_y = clamp(edit.scroll_y, 0, max_y);
}

editor_paint :: (ui: *UI_State, node: *Node) {
    paint := cast(*Editor_Data) node.paint_data;
    edit := paint.edit;
    options := paint.options;
    t := theme();
    focused := interaction_of(node).focused;

    get(edit.revision);
    get(paint.blink);
    get(paint.bar_rev);
    style := editor_text_style(ui, options);
    metrics := font_metrics(*ui.text, style.font, style.size);
    rect := node.rect;
    inner := rect;

    if paint.field inner = .{ rect.x + t.padding, rect.y + t.field_padding, max(rect.w - 2 * t.padding, 0), max(rect.h - 2 * t.field_padding, 0) };

    gutter := editor_gutter(ui, edit, options, style);

    keep_caret_visible(ui, edit, inner, gutter, style, metrics, paint.field);

    push_clip(ui, intersect(rect, node.clip));
    defer pop_clip(ui);

    first := max(cast(int) (edit.scroll_y / metrics.line_height), 0);
    last := min(cast(int) ((edit.scroll_y + inner.h) / metrics.line_height), line_count(text_buffer(edit)) - 1);
    sel_start, sel_end := selection_range(edit);
    text_left := inner.x + gutter - edit.scroll_x;
    spans: [..] Highlight_Span;
    spans.allocator = temp;
    extents: [..] Text_Extent;
    extents.allocator = temp;

    caret_line := line_of_offset(text_buffer(edit), edit.cursor);

    for line: first..last {
        y := inner.y + line * metrics.line_height - edit.scroll_y;
        ls := line_start(text_buffer(edit), line);
        le := line_end(text_buffer(edit), line);
        text := line_text(text_buffer(edit), line);

        if !paint.field && edit.line_anchors {
            for edit.line_anchors.list {
                if line_of_offset(edit.line_anchors.buffer, it.offset) != line continue;

                if it.kind == .BACKGROUND {
                    draw_rect(ui, .{ inner.x, y, inner.w, metrics.line_height }, it.color);
                }
            }
        }

        if !paint.field && line == caret_line && !has_selection(edit) && focused {
            draw_rect(ui, .{ inner.x + gutter, y, inner.w - gutter, metrics.line_height }, with_alpha(t.text, 0.05));
        }

        // Marks (search results, diagnostics) behind the text.
        for mark: edit.marks {
            if mark.end <= ls || mark.start > le continue;

            from := max(mark.start, ls) - ls;
            to := min(mark.end, le) - ls;

            // An empty mark (a diagnostic at a point) still shows, at its caret place.
            array_reset_keeping_memory(*extents);
            range_extents(*ui.text, text, from, to, style, *extents);
            if !extents.count array_add(*extents, .{ text_offset_x(*ui.text, text, from, style), 0 });

            for extents {
                x0 := text_left + it.x;
                x1 := x0 + it.width;

                if mark.underline {
                    // A four-point wave, clipped before emitting its one-point segments.
                    // Long offscreen diagnostic ranges must not grow the display list.
                    wave_end := min(x0 + max(x1 - x0, 4), rect.x + rect.w);
                    x := max(x0, rect.x);

                    while x < wave_end {
                        phase := (cast(int) (x - x0)) & 3;
                        drop := ifx phase <= 2 then phase else 1;
                        draw_rect(ui, .{ x, y + metrics.line_height - 4 + drop, min(1.0, wave_end - x), 1 }, mark.color);
                        x += 1;
                    }
                } else {
                    draw_rect(ui, .{ x0, y, max(x1 - x0, 4), metrics.line_height }, mark.color);
                }
            }
        }

        // The selection, extended a little at line ends it covers.
        if sel_end > sel_start && sel_end > ls && sel_start <= le {
            from := max(sel_start, ls) - ls;
            to := min(sel_end, le) - ls;

            // One rectangle per stretch: a range that crosses a change of direction shows in pieces.
            array_reset_keeping_memory(*extents);
            range_extents(*ui.text, text, from, to, style, *extents);

            for extents draw_rect(ui, .{ text_left + it.x, y, max(it.width, 2), metrics.line_height }, t.selection);

            // The line break it covers, after the line's end, or a caret-wide mark on an empty stretch.
            if sel_end > le || !extents.count {
                x := text_left + text_offset_x(*ui.text, text, to, style);
                w := ifx sel_end > le then glyph_advance(*ui.text, #char " ", style) / 2 else 2.0;
                draw_rect(ui, .{ x, y, w, metrics.line_height }, t.selection);
            }
        }

        // The line's text, in runs of one colour.
        if options.highlight {
            array_reset_keeping_memory(*spans);
            options.highlight(text, ls, options.highlight_data, *spans);
        }

        // The line is shaped whole, so colours never split a ligature or reorder right-to-left text.
        draw_highlighted(ui, text_left, y, text, style, spans);

        if options.line_numbers {
            number := tprint("%", line + 1);
            width := text_width(*ui.text, number, style);
            number_style := style;
            number_style.color = ifx line == caret_line then t.text else t.text_muted;
            draw_text(ui, inner.x + gutter - width - 10, y, number, number_style);
        }

        if !paint.field && edit.line_anchors {
            for edit.line_anchors.list {
                if it.kind != .DOT || line_of_offset(edit.line_anchors.buffer, it.offset) != line continue;

                column := dot_column(ui, edit, options, style);
                size := floor(column * 0.7); // whole points, so the dot stays round when snapped

                draw_rect(ui, .{ floor(inner.x + (column - size) / 2), floor(y + (metrics.line_height - size) / 2), size, size }, it.color, radius = size / 2);
            }
        }
    }

    if !paint.field editor_draw_bars(ui, paint, node, inner, gutter, style, metrics);

    // The placeholder of an empty field.
    if paint.field && text_buffer(edit).length == 0 && !focused && options.placeholder.count {
        muted := style;
        muted.color = t.text_muted;
        draw_text(ui, inner.x, inner.y, options.placeholder, muted);
    }

    {
        offset := edit.cursor;
        if edit.composing offset = min(edit.cursor, edit.anchor);

        line := line_of_offset(text_buffer(edit), offset);
        x := text_left + text_offset_x(*ui.text, line_text(text_buffer(edit), line), offset - line_start(text_buffer(edit), line), style);

        if edit.composing x += text_offset_x(*ui.text, edit.composition, edit.composition_cursor, style);

        edit.caret_rect = .{ x, inner.y + line * metrics.line_height - edit.scroll_y, 1, metrics.line_height };

        if focused && !ui.window_blurred && !options.read_only {
            ui.ime_active = true;
            ui.ime_rect = edit.caret_rect;
        }
    }

    // Preedit overlays the caret without changing the document, selection or undo history.
    if focused && edit.composing {
        offset := min(edit.cursor, edit.anchor);
        line := line_of_offset(text_buffer(edit), offset);
        ls := line_start(text_buffer(edit), line);
        x := text_left + text_offset_x(*ui.text, line_text(text_buffer(edit), line), offset - ls, style);
        y := inner.y + line * metrics.line_height - edit.scroll_y;
        width := text_width(*ui.text, edit.composition, style);

        draw_rect(ui, .{ x, y, max(width, 2), metrics.line_height }, t.editor_surface);
        draw_text(ui, x, y, edit.composition, style);
        draw_rect(ui, .{ x, y + metrics.line_height - 2, max(width, 2), 1 }, t.accent);
    }

    // The caret, blinking while the editor has focus.
    if focused && !ui.window_blurred {
        if blink_shown(ui.now, edit.caret_time) {
            ls := line_start(text_buffer(edit), caret_line);
            x := text_left + text_offset_x(*ui.text, line_text(text_buffer(edit), caret_line), edit.cursor - ls, style);
            y := inner.y + caret_line * metrics.line_height - edit.scroll_y;

            if edit.composing {
                x = ui.ime_rect.x;
                y = ui.ime_rect.y;
            }

            draw_rect(ui, .{ x, y, 1.5, metrics.line_height }, t.caret);
        }
    }

    if focused && paint.field {
        draw_rect(ui, rect, .{}, t.radius, t.border_width * 1.5, t.accent);
    }
}

without_breaks :: (text: string) -> string {
    builder: String_Builder;

    for 0..text.count - 1 {
        c := text.data[it];
        if c == #char "\n" || c == #char "\r" append(*builder, " ");
        else append(*builder, string.{ 1, *c });
    }

    return builder_to_string(*builder,, temp);
}

// Layout constants of the editing widgets, in points and seconds.

// Draws one line shaped as a whole, each glyph in the colour of the span its cluster starts in, or in
// `style`'s outside every span.
draw_highlighted :: (ui: *UI_State, x: float, y: float, line: string, style: Text_Style, spans: [] Highlight_Span) {
    baseline := y + font_metrics(*ui.text, style.font, style.size).ascent;
    run := shaped_run(*ui.text, line, style);

    for run.glyphs {
        start := run.clusters[it.cluster].start;
        color := style.color;

        for span: spans {
            if start >= span.start && start < span.end {
                color = span.color;
                break;
            }
        }

        add_glyph(ui, x, baseline, it, color);
    }
}

FIELD_MIN_WIDTH :: 120;
GUTTER_PADDING :: 20;
SCROLL_MARGIN :: 20;
CARET_BLINK_SECONDS :: 0.53;

// Whether a blinking caret or cursor that was last moved or typed at `since` is shown at `now`: solid for one blink period,
// then hidden and shown in turn. The editor's caret and the terminal's cursor share it.
blink_shown :: (now: float64, since: float64) -> bool {
    if now < since return true;

    return cast(int) ((now - since) / CARET_BLINK_SECONDS) % 2 == 0;
}
