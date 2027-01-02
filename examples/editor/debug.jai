// The debugger: `jacket debug` over `dap`, the breakpoints, the stopped line, and the panes that show the
// call stack, the variables and the program's output.

// The breakpoints of a file no document is open on; an open document keeps its own, as line marks.
File_Breakpoints :: struct {
    path: string;
    breakpoints: [..] Breakpoint;
}

Debug_Prompt :: enum {
    CONDITION;
    WATCH;
}

Breakpoint :: struct {
    line: int; // from 0
    condition: string; // one of `Debugger.conditions`, or empty to stop every time
}

// The text of a file as the program was built from it.
Built_File :: struct {
    path: string;
    text: string;
}

Debugger :: struct {
    client: Dap.Client;
    program: string; // the `jacket` to run: `JAI_EDITOR_DEBUGGER`, else the one on PATH
    closed: [..] File_Breakpoints;
    conditions: [..] string; // every condition written; a mark names one by its index from 1
    condition_path: string; // the breakpoint the condition prompt is for
    condition_line: int;
    prompt_text: Text_Edit;
    prompt: Debug_Prompt; // what the prompt asks for
    built: [..] Built_File;
    output: Text_Edit; // the program's output and the console
    input: Text_Edit; // the line typed into the console
    rows: [..] int; // the variables shown, top to bottom: indexes into `client.variables`
    setting: int = -1; // the variable a new value is being typed over; -1 for none
    setting_epoch: int; // the `client.epoch` that `setting` is an index in
    value_text: Text_Edit; // the value being typed
    menu_node: int; // the variable the open menu is about
    watch_lines: [..] Watch_Line; // the watch pane's rows, top to bottom
    restarting: bool; // start again as soon as the session has ended
    jumped: int; // the `client.epoch` and frame whose line was last shown
    seen: int; // `client.revision` as last drawn
    phase: Dap.Phase; // as last drawn
    rev: *Signal(int); // what the panes show changed
    marks_rev: *Signal(int); // the breakpoints or the stopped line changed
}

// How opaque the band behind the stopped line is.
STOP_ALPHA :: 0.22;

// What the output keeps: the oldest text goes first.
MOST_CONSOLE :: 256 * 1024;

init_debugger :: (ed: *Editor) {
    named := environment_variable("JAI_EDITOR_DEBUGGER");

    ed.debugger.program = copy_string(ifx named.count then named else "jacket");
    ed.debugger.rev = signal(0);
    ed.debugger.marks_rev = signal(0);
}

free_debugger :: (ed: *Editor) {
    debugger := *ed.debugger;

    Dap.shutdown(*debugger.client);

    for *debugger.closed {
        free(it.path);
        array_free(it.breakpoints);
    }

    array_free(debugger.closed);
    for debugger.conditions free(it);

    array_free(debugger.conditions);
    free(debugger.condition_path);
    free(*debugger.prompt_text);
    free(*debugger.value_text);
    forget_built(debugger);
    array_free(debugger.built);
    array_free(debugger.rows);
    array_free(debugger.watch_lines);
    free(debugger.program);
    free(*debugger.output);
    free(*debugger.input);
}

debugging :: (ed: *Editor) -> bool {
    return Dap.active(*ed.debugger.client);
}

stopped :: (ed: *Editor) -> bool {
    return ed.debugger.client.phase == .STOPPED;
}

// --- Breakpoints ---

// The breakpoints of `path`, on the lines its text has them on now.
breakpoints_of :: (ed: *Editor, path: string) -> [] Breakpoint {
    list: [..] Breakpoint;

    list.allocator = temp;
    doc := document_at(ed, path);

    if doc {
        for line_marks(*doc.edit) {
            if it.kind != .DOT continue;

            condition := "";

            if it.id > 0 condition = ed.debugger.conditions[it.id - 1];

            array_add(*list, .{ it.line, condition });
        }
    } else {
        for ed.debugger.closed if it.path == path for point: it.breakpoints array_add(*list, point);
    }

    return list;
}

// The lines (from 0) of the breakpoints in `path`.
breakpoint_lines :: (ed: *Editor, path: string) -> [] int {
    lines: [..] int;

    lines.allocator = temp;
    for breakpoints_of(ed, path) array_add(*lines, it.line);

    return lines;
}

// The number a mark carries for `condition`: 0 for none.
condition_id :: (ed: *Editor, condition: string) -> int {
    if !condition.count return 0;

    for ed.debugger.conditions if it == condition return it_index + 1;

    array_add(*ed.debugger.conditions, copy_string(condition));

    return ed.debugger.conditions.count;
}

// The files with a breakpoint.
breakpoint_files :: (ed: *Editor) -> [] string {
    files: [..] string;

    files.allocator = temp;

    for ed.docs if it.path.count && breakpoint_lines(ed, it.path).count array_add(*files, it.path);
    for ed.debugger.closed if it.breakpoints.count && !document_at(ed, it.path) array_add(*files, it.path);

    return files;
}

// Put a breakpoint on `line` (from 0) of `path`, or take it away.
toggle_breakpoint :: (ed: *Editor, path: string, line: int) {
    if !path.count return;

    list: [..] Breakpoint;

    list.allocator = temp;
    found := false;

    for breakpoints_of(ed, path) {
        if it.line == line found = true;
        else array_add(*list, it);
    }

    if !found array_add(*list, .{ line, "" });

    set_breakpoints_of(ed, path, list);
}

// Make the breakpoint of `path` on `line` stop only when `condition` holds, adding it if there is none.
// An empty condition stops every time.
set_condition :: (ed: *Editor, path: string, line: int, condition: string) {
    list: [..] Breakpoint;

    list.allocator = temp;
    found := false;
    kept := "";

    id := condition_id(ed, condition);

    if id kept = ed.debugger.conditions[id - 1];

    for breakpoints_of(ed, path) {
        point := it;

        if point.line == line {
            point.condition = kept;
            found = true;
        }

        array_add(*list, point);
    }

    if !found array_add(*list, .{ line, kept });

    set_breakpoints_of(ed, path, list);
}

toggle_breakpoint_at_caret :: (ed: *Editor) {
    doc := breakpoint_document(ed);

    if !doc return;

    line, _ := caret_position(view(doc));

    toggle_breakpoint(ed, doc.path, line);
}

// The active document, if breakpoints can go in it; says why not otherwise.
breakpoint_document :: (ed: *Editor) -> *Document {
    doc := active_document(ed);

    if !doc return null;

    if !doc.path.count || !Str.ends_with(doc.path, ".jai") {
        set_status(ed, "Breakpoints go in .jai files");
        return null;
    }

    return doc;
}

// Ask for the condition of the breakpoint on the caret's line, starting from the one it has.
edit_condition :: (ed: *Editor) {
    doc := breakpoint_document(ed);

    if !doc return;

    line, _ := caret_position(view(doc));
    condition := "";

    for breakpoints_of(ed, doc.path) if it.line == line condition = it.condition;

    ed.debugger.prompt = .CONDITION;
    free(ed.debugger.condition_path);
    ed.debugger.condition_path = copy_string(doc.path);
    ed.debugger.condition_line = line;
    set_contents(*ed.debugger.prompt_text, condition);
    set(ed.debug_prompt_open, true);
}

// Print in the console what the name at the caret is in the selected frame.
evaluate_at_caret :: (ed: *Editor) {
    doc := active_document(ed);

    if !doc return;

    text := contents(view(doc));
    at := view(doc).cursor;
    start, end := at, at;

    while start > 0 && identifier_byte(text[start - 1]) start -= 1;
    while end < text.count && identifier_byte(text[end]) end += 1;

    expression := expression_at(text, start, end);

    if !expression.count {
        set_status(ed, "Put the caret on a name");
        return;
    }

    show_panel(ed, "console");
    Dap.evaluate(*ed.debugger.client, expression);
    refresh_debugger(ed);
}

// Ask for an expression to watch.
ask_watch :: (ed: *Editor) {
    ed.debugger.prompt = .WATCH;
    set_contents(*ed.debugger.prompt_text, "");
    show_debugger(ed);
    set(ed.debug_prompt_open, true);
}

submit_debug_prompt :: (ed: *Editor) {
    set(ed.debug_prompt_open, false);

    text := contents(*ed.debugger.prompt_text);

    if ed.debugger.prompt == {
        case .CONDITION;
            set_condition(ed, ed.debugger.condition_path, ed.debugger.condition_line, text);
        case .WATCH;
            Dap.add_watch(*ed.debugger.client, text);
            refresh_debugger(ed);
    }
}

// Breakpoints without conditions on `lines` of `path`, in place of those it had.
set_breakpoint_lines :: (ed: *Editor, path: string, lines: [] int) {
    list: [..] Breakpoint;

    list.allocator = temp;
    for lines array_add(*list, .{ it, "" });

    set_breakpoints_of(ed, path, list);
}

set_breakpoints_of :: (ed: *Editor, path: string, list: [] Breakpoint) {
    doc := document_at(ed, path);

    if doc {
        mark_document(ed, doc, list);
    } else {
        entry: *File_Breakpoints;

        for *ed.debugger.closed if it.path == path entry = it;

        if !entry {
            entry = array_add(*ed.debugger.closed);
            entry.path = copy_string(path);
        }

        array_reset(*entry.breakpoints);
        for list array_add(*entry.breakpoints, it);
    }

    send_breakpoints(ed, path);
    bump(ed.debugger.marks_rev);
}

// Show the breakpoints (those of `list`) and the stopped line on every view of `doc`.
mark_document :: (ed: *Editor, doc: *Document, list: [] Breakpoint) {
    entered := enter_ui(ed);

    defer leave_ui(entered);

    t := theme();
    client := *ed.debugger.client;
    marks: [..] Line_Mark;

    marks.allocator = temp;

    // Grey until placed; a breakpoint with a condition has its own colour.
    for list {
        placed := Dap.verified(client, doc.path, built_line(ed, doc.path, it.line) + 1);
        color := ifx !placed then t.text_muted else ifx it.condition.count then t.accent else t.error;

        array_add(*marks, .{ it.line, color, .DOT, condition_id(ed, it.condition) });
    }

    path, line := stopped_at(ed);

    if path == doc.path {
        color := with_alpha(ifx client.frame == 0 then t.warning else t.accent, STOP_ALPHA);
        array_add(*marks, .{ line = line, color = color, kind = .BACKGROUND });
    }

    for 0..doc.views.count {
        edit := ifx it == 0 then *doc.edit else doc.views[it - 1];

        if edit set_line_marks(edit, marks);
    }
}

// Mark `doc` with the breakpoints it has and the stopped line.
remark :: (ed: *Editor, doc: *Document) {
    if doc.path.count mark_document(ed, doc, breakpoints_of(ed, doc.path));
}

// A document that is closing keeps its breakpoints here.
remember_breakpoints :: (ed: *Editor, doc: *Document) {
    if !doc.path.count return;

    list := breakpoints_of(ed, doc.path);

    // Changes that are thrown away take the lines back to where the file has them.
    if is_dirty(doc) && doc.on_disk {
        for *list it.line = map_line(contents(*doc.edit), doc.disk_text, it.line);
    }

    for *ed.debugger.closed if it.path == doc.path {
        array_reset(*it.breakpoints);
        for point: list array_add(*it.breakpoints, point);
        return;
    }

    if !list.count return;

    entry := array_add(*ed.debugger.closed);
    entry.path = copy_string(doc.path);
    for list array_add(*entry.breakpoints, it);
}

// A document that opens takes back the breakpoints kept for its file.
restore_breakpoints :: (ed: *Editor, doc: *Document) {
    for ed.debugger.closed {
        if it.path != doc.path continue;

        list: [..] Breakpoint;

        list.allocator = temp;
        for point: it.breakpoints array_add(*list, point);

        free(it.path);
        array_free(it.breakpoints);
        array_ordered_remove_by_index(*ed.debugger.closed, it_index);
        mark_document(ed, doc, list);

        return;
    }

    remark(ed, doc);
}

// The text of `doc` was replaced by what is on disk: keep the breakpoints on their lines.
move_breakpoints :: (ed: *Editor, doc: *Document, old: string, list: [] Breakpoint) {
    moved: [..] Breakpoint;

    moved.allocator = temp;

    for list {
        line := map_line(old, contents(*doc.edit), it.line);

        array_add(*moved, .{ line, it.condition });
    }

    mark_document(ed, doc, moved);
}

// Keep the breakpoints in the configuration, at the lines the files on disk have them on.
save_breakpoints :: (ed: *Editor) {
    free_json(*ed.config.breakpoints);

    entries: [..] Breakpoint_Lines;

    for path: breakpoint_files(ed) {
        lines: [..] int;
        conditions: [..] string;
        doc := document_at(ed, path);

        for breakpoints_of(ed, path) {
            line := it.line;

            if doc && is_dirty(doc) && doc.on_disk line = map_line(contents(*doc.edit), doc.disk_text, line);

            array_add(*lines, line);
            array_add(*conditions, ifx it.condition.count then copy_string(it.condition) else "");
        }

        relative, inside := Fs.relative_to(path, ed.root);

        array_add(*entries, .{ copy_string(ifx inside then relative else path), lines, conditions });
    }

    ed.config.breakpoints = entries;

    free_json(*ed.config.watches);

    watches: [..] string;

    for ed.debugger.client.watches array_add(*watches, copy_string(it.expression));

    ed.config.watches = watches;
}

// Take back the breakpoints the configuration kept for this folder.
restore_saved_breakpoints :: (ed: *Editor) {
    if absolute_path(ed.config.files_root) != absolute_path(ed.root) return;

    for ed.config.watches Dap.add_watch(*ed.debugger.client, it);

    for entry: ed.config.breakpoints {
        path := ifx is_absolute(entry.file) then entry.file else tprint("%/%", ed.root, entry.file);

        if !file_exists(path) continue;

        list: [..] Breakpoint;

        list.allocator = temp;

        for line: entry.lines {
            id := 0;

            if it_index < entry.conditions.count id = condition_id(ed, entry.conditions[it_index]);

            array_add(*list, .{ line, ifx id then ed.debugger.conditions[id - 1] else "" });
        }

        set_breakpoints_of(ed, path, list);
    }
}

// --- Where lines are ---

document_at :: (ed: *Editor, path: string) -> *Document {
    for ed.docs if it.path == path return it;

    return null;
}

forget_built :: (debugger: *Debugger) {
    for *debugger.built {
        free(it.path);
        free(it.text);
    }

    array_reset(*debugger.built);
}

// Keep what `path` has on disk, which the build reads.
remember_built :: (ed: *Editor, path: string) -> string {
    for ed.debugger.built if it.path == path return it.text;

    text, ok := read_entire_file(path);

    if !ok return "";

    array_add(*ed.debugger.built, .{ copy_string(path), text });

    return text;
}

// The text of `path` in the editor, or on disk when no document is open on it ("" when it cannot be read).
current_text :: (ed: *Editor, path: string) -> string {
    doc := document_at(ed, path);

    if doc return contents(*doc.edit);

    text, ok := read_entire_file(path,, temp);

    return ifx ok then text else "";
}

// The line (from 0) of the program's text that line `line` of the editor's text is.
built_line :: (ed: *Editor, path: string, line: int) -> int {
    if !debugging(ed) return line;

    text := remember_built(ed, path);
    now := current_text(ed, path);

    if !text.count || !now.count return line;

    return map_line(now, text, line);
}

// The line (from 0) of the editor's text that line `line` of the program's text is.
shown_line :: (ed: *Editor, path: string, line: int) -> int {
    text := remember_built(ed, path);
    now := current_text(ed, path);

    if !text.count || !now.count return line;

    return map_line(text, now, line);
}

// The file and line (from 0, in the editor's text) of the selected frame, or "" when the program runs.
stopped_at :: (ed: *Editor) -> string, int {
    client := *ed.debugger.client;

    if client.phase != .STOPPED || client.frame < 0 || client.frame >= client.frames.count return "", 0;

    frame := client.frames[client.frame];

    if !frame.path.count return "", 0;

    return frame.path, shown_line(ed, frame.path, frame.line - 1);
}

// Tell the adapter the breakpoints of `path` in the program's lines.
send_breakpoints :: (ed: *Editor, path: string) {
    lines: [..] int;
    conditions: [..] string;

    lines.allocator = temp;
    conditions.allocator = temp;

    for breakpoints_of(ed, path) {
        line := built_line(ed, path, it.line) + 1;
        known := false;

        for found: lines if found == line known = true;

        if known continue;

        array_add(*lines, line);
        array_add(*conditions, it.condition);
    }

    Dap.set_breakpoints(*ed.debugger.client, path, lines, conditions);
}

// --- The session ---

// What `jacket debug` is to build: the project in the folder, else its `main.jai`, else the open file.
debug_target :: (ed: *Editor) -> target: string, ok: bool {
    if file_exists(tprint("%/jacket.toml", ed.root)) return "", true;
    if file_exists(tprint("%/main.jai", ed.root)) return "main.jai", true;

    doc := active_document(ed);

    if doc && doc.path.count && Str.ends_with(doc.path, ".jai") return doc.path, true;

    return "", false;
}

// Start a session, or continue a stopped one.
start_debugging :: (ed: *Editor) {
    client := *ed.debugger.client;

    if client.phase == .STOPPED {
        Dap.resume(client);
        refresh_debugger(ed);
        return;
    }

    if Dap.active(client) return;

    target, ok := debug_target(ed);

    if !ok {
        set_status(ed, "Open a .jai file to debug");
        return;
    }

    // The build reads the disk, so what was typed goes there first, unless that would lose a change
    // someone else made to a file: then ask, as Save does.
    for ed.docs if it.path.count && is_dirty(it) && changed_outside(it) {
        ask_save_over(ed, it);
        return;
    }

    saved := 0;

    for ed.docs {
        if !it.path.count || !is_dirty(it) continue;
        if !write_document(ed, it) return;

        saved += 1;
    }

    forget_built(*ed.debugger);
    set_contents(*ed.debugger.output, "");
    Dap.clear_breakpoints(client);

    for breakpoint_files(ed) send_breakpoints(ed, it);

    command: [..] string;

    command.allocator = temp;
    array_add(*command, ed.debugger.program, "debug");
    if target.count array_add(*command, target);

    started := Dap.start(client, command, ed.root, "{}");

    // What the files hold now is what gets built.
    if started for ed.docs if it.path.count remember_built(ed, it.path);

    if started set_status(ed, tprint("%Building for the debugger", ifx saved then "Saved your changes. " else ""));
    else set_status(ed, client.ended);

    show_debug_panes(ed);
    refresh_debugger(ed);
    restart_poll(ed);
}

stop_debugging :: (ed: *Editor) {
    ed.debugger.restarting = false;
    Dap.stop(*ed.debugger.client);
    refresh_debugger(ed);
}

// End the session; the next one starts when it has ended, without holding up the window.
restart_debugging :: (ed: *Editor) {
    if !debugging(ed) {
        start_debugging(ed);
        return;
    }

    stop_debugging(ed);
    ed.debugger.restarting = true;
    start_again(ed);
}

start_again :: (ed: *Editor) {
    if !ed.debugger.restarting || debugging(ed) return;

    ed.debugger.restarting = false;
    start_debugging(ed);
}

pause_debugging :: (ed: *Editor) {
    Dap.pause(*ed.debugger.client);
}

step_over :: (ed: *Editor) {
    Dap.step_over(*ed.debugger.client);
    refresh_debugger(ed);
}

step_in :: (ed: *Editor) {
    Dap.step_in(*ed.debugger.client);
    refresh_debugger(ed);
}

step_out :: (ed: *Editor) {
    Dap.step_out(*ed.debugger.client);
    refresh_debugger(ed);
}

submit_console :: (ed: *Editor) {
    text := contents(*ed.debugger.input);

    if !text.count return;

    Dap.evaluate(*ed.debugger.client, text);
    set_contents(*ed.debugger.input, "");
    refresh_debugger(ed);
}

// Read the adapter, then show what changed. The timer of `poll_tick` calls it.
poll_debugger :: (ed: *Editor) {
    if !debugging(ed) return;

    Dap.poll(*ed.debugger.client);
    refresh_debugger(ed);
}

refresh_debugger :: (ed: *Editor) {
    entered := enter_ui(ed);

    defer leave_ui(entered);

    debugger := *ed.debugger;
    client := *debugger.client;
    output := Dap.take_output(client);

    if output.count append_console(debugger, output);
    if client.revision == debugger.seen return;

    debugger.seen = client.revision;

    if client.hover.value.count debugger_hover_reply(ed);

    list_rows(debugger);

    if debugger.phase != client.phase {
        debugger.phase = client.phase;

        if client.phase == .STOPPED || client.phase == .RUNNING set_status(ed, debug_text(client));
    }

    // Show the line of the selected frame once, when it changes.
    path, line := stopped_at(ed);

    if path.count && debugger.jumped != client.epoch {
        debugger.jumped = client.epoch;

        if file_exists(path) {
            doc := open_document(ed, path);

            if doc {
                start := line_start(text_buffer(view(doc)), clamp(line, 0, line_count(text_buffer(view(doc))) - 1));
                select_range(doc, start, start);
            }
        }
    }

    // The session ended: say so, and let lines go back to being the editor's.
    if client.phase == .IDLE && client.ended.count {
        set_status(ed, client.ended);
        forget_built(debugger);
    }

    for ed.docs remark(ed, it);

    bump(debugger.marks_rev);
    bump(debugger.rev);
    start_again(ed);
}

append_console :: (debugger: *Debugger, text: string) {
    edit := *debugger.output;

    move_caret(edit, edit.buffer.length);
    insert_text(edit, text);

    // The buffer keeps what was typed into it for undo, so it is rewritten before that grows without end.
    if edit.buffer.length <= MOST_CONSOLE && edit.buffer.added.count <= MOST_CONSOLE return;

    all := contents(edit);
    cut := max(all.count - MOST_CONSOLE, 0);

    // Start on a line, or at least on a character.
    if cut {
        newline := find_index_from_left(all, #char "\n", cut);

        if newline >= 0 && newline + 1 < all.count cut = newline + 1;
        else while cut < all.count && (all[cut] & 0xC0) == 0x80 cut += 1;
    }

    set_contents(edit, copy_string(slice(all, cut, all.count - cut),, temp));
    move_caret(edit, edit.buffer.length);
}

// Puts a field over a variable's row, holding its value, to be typed over.
begin_set_value :: (ed: *Editor) {
    debugger := *ed.debugger;

    if !stopped(ed) return;

    debugger.setting = debugger.menu_node;
    debugger.setting_epoch = debugger.client.epoch;
    set_contents(*debugger.value_text, debugger.client.variables[debugger.setting].value);
    select_all(*debugger.value_text);
    bump(debugger.rev);
}

end_set_value :: (ed: *Editor) {
    ed.debugger.setting = -1;
    bump(ed.debugger.rev);
}

// The variables in view: each open variable is followed by its members.
list_rows :: (debugger: *Debugger) {
    // A stop elsewhere lists other variables.
    if debugger.setting_epoch != debugger.client.epoch debugger.setting = -1;

    array_reset(*debugger.rows);
    for debugger.client.scopes add_row(debugger, it);

    array_reset(*debugger.watch_lines);

    for debugger.client.watches add_watch_line(debugger, it_index, it.node, 0);
}

// A row of the watch pane: a watch, or a member of the value a watch opens into.
Watch_Line :: struct {
    watch: int;
    node: int; // in `client.variables`; -1 for a watch whose value has no members
    depth: int;
}

add_watch_line :: (debugger: *Debugger, watch: int, node: int, depth: int) {
    array_add(*debugger.watch_lines, .{ watch, node, depth });

    if node < 0 return;

    variable := debugger.client.variables[node];

    if variable.open for variable.children add_watch_line(debugger, watch, it, depth + 1);
}

add_row :: (debugger: *Debugger, node: int) {
    array_add(*debugger.rows, node);

    variable := debugger.client.variables[node];

    if variable.open for variable.children add_row(debugger, it);
}

// --- Panes ---

show_debug_panes :: (ed: *Editor) {
    show_debugger(ed);
    show_panel(ed, "console");
}

// The call stack and variables live beside the file tree.
show_debugger :: (ed: *Editor) {
    if !dock_is_open(ed.dock, "debug") dock_move(ed.dock, "debug", "files", .CENTER);

    dock_select(ed.dock, "debug");
}

debug_status :: (ed: *Editor) -> string {
    get(ed.debugger.rev);

    return debug_text(*ed.debugger.client);
}

// What the debugger is doing, in words.
debug_text :: (client: *Dap.Client) -> string {
    if client.phase == {
        case .IDLE; return ifx client.ended.count then client.ended else "Not debugging";
        case .STARTING; return "Starting the debugger…";
        case .BUILDING; return "Building…";
        case .RUNNING; return "Running";
        case .STOPPED; return tprint("Paused: %", client.stop_reason);
        case .ENDING; return "Ending…";
    }

    return "";
}

debug_button :: (ed: *Editor, text: string, icon: Icon, hint: string, run: (ed: *Editor)) {
    button(text, .{ variant = .SUBTLE, icon = icon, tooltip = hint, on_click = handler(ed, run) });
}

build_debug_pane :: (ed: *Editor) {
    for column(.{ grow = 1 }) {
        // No gaps: the five step buttons have to fit a narrow sidebar.
        for row(.{ padding_x = 4, padding_y = 4, align = .CENTER }) {
            show(ed, (ed: *Editor) -> bool {
                get(ed.debugger.rev);
                return !debugging(ed);
            }, (ed: *Editor) {
                debug_button(ed, "Start", .PLAY, "Start debugging (F5)", start_debugging);
            });
            show(ed, (ed: *Editor) -> bool {
                get(ed.debugger.rev);
                return stopped(ed);
            }, (ed: *Editor) {
                for row() {
                    debug_button(ed, "", .PLAY, "Continue (F5)", start_debugging);
                    debug_button(ed, "", .STEP, "Step over (F10)", step_over);
                    debug_button(ed, "", .ARROW_DOWN, "Step into (F11)", step_in);
                    debug_button(ed, "", .ARROW_UP, "Step out (Shift+F11)", step_out);
                }
            });
            show(ed, (ed: *Editor) -> bool {
                get(ed.debugger.rev);
                return ed.debugger.client.phase == .RUNNING;
            }, (ed: *Editor) {
                debug_button(ed, "Pause", .PAUSE, "Pause (F6)", pause_debugging);
            });
            show(ed, (ed: *Editor) -> bool {
                get(ed.debugger.rev);
                return debugging(ed);
            }, (ed: *Editor) {
                debug_button(ed, "", .STOP, "Stop (Shift+F5)", stop_debugging);
            });
        }

        label(ed, debug_status, .{ muted = true, padding = 8 });

        for column(.{ grow = 1 }) {
            label("CALL STACK", .{ weight = .SEMIBOLD, size = small_size(), padding = 8 });
            tree_view(stack_model(ed), .{ grow = 1, padding = 4 });
        }

        for row(.{ padding_x = 8, align = .CENTER }) {
            label("WATCH", .{ grow = 1, weight = .SEMIBOLD, size = small_size() });
            button("", .{ variant = .SUBTLE, icon = .PLUS, tooltip = "Add a watch", on_click = handler(ed, ask_watch) });
        }

        for column() {
            each(ed, watch_line_count, watch_line_key, watch_row);
        }

        for column(.{ grow = 2 }) {
            label("VARIABLES", .{ weight = .SEMIBOLD, size = small_size(), padding = 8 });
            tree_view(variables_model(ed), .{ grow = 1, padding = 4 });
        }
    }
}

watch_line_count :: (ed: *Editor) -> int {
    get(ed.debugger.rev);

    return ed.debugger.watch_lines.count;
}

// A row is rebuilt when what it stands for changes, or whether it opens.
watch_line_key :: (ed: *Editor, index: int) -> u64 {
    line := ed.debugger.watch_lines[index];
    client := *ed.debugger.client;

    if line.node < 0 return hash_text(tprint("% %", line.watch, client.watches[line.watch].expression)) | 1;

    variable := client.variables[line.node];

    return hash_text(tprint("% % % % %", line.watch, variable.path, line.depth, variable.reference > 0, variable.open)) | 1;
}

Watch_Row :: struct {
    ed: *Editor;
    index: *Signal(int); // where the row is in `watch_lines` now
}

// The line a row shows, unless the list has shrunk under it.
watch_line :: (row: *Watch_Row) -> Watch_Line, bool {
    get(row.ed.debugger.rev);

    index := get(row.index);

    if index >= row.ed.debugger.watch_lines.count return .{}, false;

    return row.ed.debugger.watch_lines[index], true;
}

watch_text :: (row: *Watch_Row) -> string {
    line, found := watch_line(row);

    if !found return "";

    client := *row.ed.debugger.client;

    if line.depth return variable_label(client.variables[line.node]);

    watch := client.watches[line.watch];

    if !watch.value.count return watch.expression;

    return tprint("% = %", watch.expression, watch.value);
}

watch_row :: (ed: *Editor, item: *Each_Item) {
    watch := scoped_new(Watch_Row);
    watch.ed = ed;
    watch.index = item.index;

    line := ed.debugger.watch_lines[peek(item.index)];
    opens := false;
    open := false;

    if line.node >= 0 {
        variable := ed.debugger.client.variables[line.node];
        opens = variable.reference > 0 || variable.more;
        open = variable.open;
    }

    for row(.{ padding_x = 8 + line.depth * 14.0, gap = 4, align = .CENTER }) {
        if opens {
            chevron := button("", .{ variant = .SUBTLE, icon = ifx open then Icon.CHEVRON_DOWN else .CHEVRON_RIGHT, on_click = handler(watch, (watch: *Watch_Row) {
                line, found := watch_line(watch);

                if found && line.node >= 0 Dap.toggle(*watch.ed.debugger.client, line.node);

                refresh_debugger(watch.ed);
            }) });

            set_label(chevron, ifx open then "Close this watch" else "Open this watch");
        }

        label(watch, watch_text, .{ grow = 1 });

        if !line.depth {
            close := button("", .{ variant = .SUBTLE, icon = .CLOSE, tooltip = "Remove this watch", on_click = handler(watch, (watch: *Watch_Row) {
                line, found := watch_line(watch);

                if found Dap.remove_watch(*watch.ed.debugger.client, line.watch);

                refresh_debugger(watch.ed);
            }) });

            set_label(close, "Remove this watch");
        }
    }
}

// The stack's rows: with several threads, each thread and under the selected one its frames.
stack_row_count :: (ed: *Editor) -> int {
    client := *ed.debugger.client;

    if client.threads.count > 1 return client.threads.count + client.frames.count;

    return client.frames.count;
}

// Row `index` as (thread, frame): one of the two is -1.
stack_row :: (ed: *Editor, index: int) -> thread: int, frame: int {
    client := *ed.debugger.client;

    if client.threads.count <= 1 return -1, index;

    at := index;

    for client.threads {
        if at == 0 return it_index, -1;

        at -= 1;

        if it.id != client.thread continue;
        if at < client.frames.count return -1, at;

        at -= client.frames.count;
    }

    return -1, -1;
}

stack_key :: (ed: *Editor, index: int) -> u64 {
    client := *ed.debugger.client;
    thread, frame := stack_row(ed, index);

    if thread >= 0 return cast(u64) client.threads[thread].id * 2 + 1;

    if frame < 0 || frame >= client.frames.count return 0;

    found := client.frames[frame];

    return (hash_text(tprint("% % % %", frame, found.name, found.path, found.line)) | 1) << 1;
}

stack_model :: (ed: *Editor) -> Tree_Model {
    model := Tree_Model.{ data = ed };

    model.count = (data: *void) -> int {
        ed := cast(*Editor) data;

        get(ed.debugger.rev);

        return stack_row_count(ed);
    };

    model.item = (data: *void, index: int) -> Tree_Item {
        ed := cast(*Editor) data;
        client := *ed.debugger.client;
        thread, frame := stack_row(ed, index);

        if thread >= 0 {
            found := client.threads[thread];

            return .{ key = stack_key(ed, index), label = found.name, description = "thread", icon = .CHEVRON_RIGHT, expandable = false };
        }

        if frame < 0 || frame >= client.frames.count return .{ key = 0, label = "" };

        found := client.frames[frame];
        place := ifx found.path.count then tprint("  %:%", file_name_of(found.path), found.line) else "";

        return .{ key = stack_key(ed, index), label = tprint("%%", found.name, place), description = "frame", depth = ifx client.threads.count > 1 then 1 else 0 };
    };

    model.selected = (data: *void, key: u64) -> bool {
        ed := cast(*Editor) data;

        get(ed.debugger.rev);

        client := *ed.debugger.client;

        for 0..stack_row_count(ed) - 1 {
            if stack_key(ed, it) != key continue;

            _, frame := stack_row(ed, it);

            return frame >= 0 && frame == client.frame;
        }

        return false;
    };

    model.activate = (data: *void, key: u64, on_chevron: bool) {
        ed := cast(*Editor) data;
        client := *ed.debugger.client;

        for 0..stack_row_count(ed) - 1 {
            if stack_key(ed, it) != key continue;

            thread, frame := stack_row(ed, it);

            if thread >= 0 Dap.select_thread(client, client.threads[thread].id);
            else Dap.select_frame(client, frame);

            refresh_debugger(ed);

            return;
        }
    };

    return model;
}

variable_key :: (ed: *Editor, node: int) -> u64 {
    variable := ed.debugger.client.variables[node];

    return hash_text(tprint("% % %", node, variable.path, variable.value)) | 1;
}

// The key of the row that is a field for a new value.
setting_key :: (ed: *Editor) -> u64 {
    return hash_text(tprint("set %", ed.debugger.setting)) | 1;
}

variable_for_key :: (ed: *Editor, key: u64) -> int {
    for ed.debugger.rows if variable_key(ed, it) == key return it;

    return -1;
}

variable_label :: (variable: Dap.Variable) -> string {
    if variable.scope || variable.more return variable.name;
    if variable.value.count return tprint("% = %", variable.name, variable.value);

    return tprint("%: %", variable.name, variable.type_name);
}

variables_model :: (ed: *Editor) -> Tree_Model {
    model := Tree_Model.{ data = ed };

    model.count = (data: *void) -> int {
        ed := cast(*Editor) data;

        get(ed.debugger.rev);

        return ed.debugger.rows.count;
    };

    model.item = (data: *void, index: int) -> Tree_Item {
        ed := cast(*Editor) data;

        if index >= ed.debugger.rows.count return .{ key = 0, label = "" };

        node := ed.debugger.rows[index];
        variable := ed.debugger.client.variables[node];
        depth := 0;
        at := variable.parent;

        while at >= 0 {
            depth += 1;
            at = ed.debugger.client.variables[at].parent;
        }

        if node == ed.debugger.setting {
            return .{ key = setting_key(ed), label = variable.name, description = variable.type_name, depth = depth, edit = *ed.debugger.value_text };
        }

        return .{ key = variable_key(ed, node), label = variable_label(variable), description = variable.type_name, depth = depth, expandable = variable.reference > 0 };
    };

    model.submit = (data: *void, key: u64) {
        ed := cast(*Editor) data;

        if ed.debugger.setting < 0 || key != setting_key(ed) return;

        Dap.set_value(*ed.debugger.client, ed.debugger.setting, contents(*ed.debugger.value_text));
        end_set_value(ed);
    };

    model.cancel = (data: *void, key: u64) {
        ed := cast(*Editor) data;

        if ed.debugger.setting >= 0 && key == setting_key(ed) end_set_value(ed);
    };

    model.context = (data: *void, key: u64) {
        ed := cast(*Editor) data;
        node := variable_for_key(ed, key);

        if node < 0 return;

        variable := ed.debugger.client.variables[node];

        if variable.scope || variable.more return;

        ed.debugger.menu_node = node;

        entries: [..] Menu_Entry;

        entries.allocator = temp;
        array_add(*entries, .{ label = "Set Value…", enabled = stopped(ed), on_select = handler(ed, begin_set_value) });
        context_menu(ed.ui, entries, .{ min_width = 160 });
    };

    model.expanded = (data: *void, key: u64) -> bool {
        ed := cast(*Editor) data;

        get(ed.debugger.rev);

        node := variable_for_key(ed, key);

        return node >= 0 && ed.debugger.client.variables[node].open;
    };

    model.activate = (data: *void, key: u64, on_chevron: bool) {
        ed := cast(*Editor) data;
        node := variable_for_key(ed, key);

        if node < 0 return;

        Dap.toggle(*ed.debugger.client, node);
        refresh_debugger(ed);
    };

    return model;
}

build_console_pane :: (ed: *Editor) {
    for column(.{ grow = 1 }) {
        text_editor(*ed.debugger.output, .{ read_only = true });

        text_field(*ed.debugger.input, .{ placeholder = "Evaluate in the stopped frame", on_submit = handler(ed, submit_console) });
    }
}

// --- The gutter ---

gutter_clicked :: (data: *void, line: int) {
    pane := cast(*Pane) data;

    toggle_breakpoint(pane.ed, pane.doc.path, line);
}
