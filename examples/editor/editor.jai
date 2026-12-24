// The editor: documents in tabs, a file tree that follows the disk, search with regular
// expressions, a quick-open prompt, keyboard shortcuts and a status line.
//
// The widgets are declared once, by `build`, and never again. What changes while the editor runs
// lives in signals: the active tab, the status text, the search and prompt state, one version and
// caret signal per document. A widget that shows such a value reads it inside a binding, so only
// that widget updates. The two things that really change shape, the open tabs and the tree rows,
// are `each` lists, and the editor pane is rebuilt when the active document changes.
// main.jai opens a window for it and smoke-session.jai drives it without one.

#import "Basic";
#import "Input";
#import "File";
#import "File_Utilities";
#import "Sort";
#import "File_Watcher";
#import "Extensions/UI";
#import "Extensions/Color";
#import "Extensions/Json";
#import "Extensions/System";
#import "Extensions/Text_Buffer";

Lsp :: #import,dir "lsp";
Dap :: #import,dir "dap";
Term :: #import "Extensions/Terminal";
Str :: #import "String";
Fmt :: #import "Extensions/Jai_Format";

Re :: #import "Extensions/Regex";

#load "config.jai";
#load "theme.jai";
#load "highlight.jai";
#load "language.jai";
#load "completion.jai";
#load "semantic.jai";
#load "native.jai";
#load "files.jai";
#load "hover.jai";
#load "markdown.jai";
#load "lines.jai";
#load "debug.jai";
#load "ui.jai";

// Where a document's caret is, for the status line.
Doc_Caret :: struct {
    line: int;
    column: int;
}

// One open file.
Document :: struct {
    id: u64; // never reused, so a tab can name its document after the list changed
    path: string; // empty for a new unsaved document
    name: string;
    edit: Text_Edit; // the text, and the view of group 0
    views: [..] *Text_Edit; // the views of the groups after the first, by group number less one: they share the text of `edit`. See `view_in`.
    saved_version: int; // the buffer version that is on disk
    lsp_version: int = -1;
    lsp_text: string;
    diagnostics: Json_Value;
    diagnostic_version: int = -1;
    diagnostic_marks: [..] Text_Mark;
    tokens: [..] Semantic_Run; // the language server's semantic tokens, for the text in `token_text`
    token_text: string;
    view: [..] Semantic_Run; // `tokens` moved through the edits since, valid for buffer version `view_version`
    view_version: int = -1;
    token_data: [..] int; // the numbers of the last full or delta answer, which the next delta changes
    token_result_id: string; // the server's name for `token_data`
    token_uri: string; // the document's URI when it was given
    tokens_version: int = -1; // the version of the text a full or delta answer described
    sides: int; // the groups that show it, a bit each by group number
    side: int; // the group whose view the editor acts on
    close_armed: bool; // closing a document with unsaved changes needs a second request
    armed_version: int; // the text the first request was about: an edit since then needs a new one
    disk_text: string; // what the file held when it was last read or written; owned
    on_disk: bool; // `disk_text` is known: the file was read or written

    // What the widgets watch. The signals belong to `scope`, and `sync_doc` keeps them current.
    scope: *Scope;
    version: *Signal(int); // the buffer version
    dirty: *Signal(bool);
    caret: *Signal(Doc_Caret);
    diagnostics_rev: *Signal(int); // the diagnostics or their marks were replaced
    retired_at: int; // the flush count when it was closed
}

// One row of the file tree.
Tree_Entry :: struct {
    path: string;
    name: string;
    depth: int;
    is_directory: bool;
    editing: bool; // not an entry: the row where a name is being typed (a new entry, or the renamed one)
}

// The most editor groups open at once.
MAX_GROUPS :: 16;

// What the bar under the title bar is asking.
Question :: enum {
    NONE;
    CLOSE_UNSAVED; // the window was closed while documents have unsaved changes
    SAVE_OVER; // the file of document `asked_doc` changed since it was read
}

// Everything the editor shows and remembers.
Editor :: struct {
    ui: *UI_State;
    dock: *Dock; // the panes: files, the editor, problems
    config: Config;
    config_file: string;
    config_problem: string; // why `config_file` did not load; while set, it is not written
    root: string;
    docs: [..] *Document;
    retired: [..] *Document; // closed, kept until a frame has taken their widgets down
    next_doc_id: u64;
    tree: [..] Tree_Entry;
    expanded: [..] string;
    tree_dirty: bool = true;
    watcher: File_Watcher(Editor);
    watching: bool;
    watcher_initialized: bool;
    next_poll: float64; // seconds until the next poll of the watcher and the language server; 0 for none
    watch_wait: float64 = WATCH_POLL_SECONDS; // how long the watcher asked to wait last

    // Signals. Every one is created by `init_state` and lives as long as the UI.
    active: *Signal(int); // index of the shown document in `docs`
    docs_rev: *Signal(int); // a document was opened, closed or renamed
    root_rev: *Signal(int);
    tree_rev: *Signal(int); // the tree rows were listed again
    expanded_rev: *Signal(int);
    line_numbers: *Signal(bool);
    status: *Signal(string);
    search_open: *Signal(bool);
    search_regex: *Signal(bool);
    query_rev: *Signal(int); // the search text changed
    search_rev: *Signal(int); // the matches were found again
    quick_open_open: *Signal(bool);
    replace_asked: string; // the existing file the Save As prompt was last asked to replace
    debug_prompt_open: *Signal(bool); // the prompt for a condition or a watch
    prompt_kind: *Signal(Dialog_Kind);
    question: *Signal(Question);
    asked_doc: u64;
    entry_error: *Signal(string); // what is wrong with the name being typed in the tree; empty for nothing
    entry_rev: *Signal(int); // a name entry began: the tree shows its row
    popup_rev: *Signal(int); // the hover or completion popups changed
    tick: *Signal(int); // the language server or the watcher started, stopped or changed state: what shows them draws again
    poll_rev: *Signal(int); // arms the next poll; nothing is drawn from it
    pane_keys: [MAX_GROUPS] *Memo(u64); // which document each editor group shows, and how
    shown: [MAX_GROUPS] *Signal(u64); // the id of the document each group shows; 0 for none
    focus_group: *Signal(int); // the group the keyboard and the file tree act on
    group_panes: [MAX_GROUPS] Group_Pane;
    groups: Split_Tree; // how the editor groups are split: its leaves are group numbers

    search_query: Text_Edit;
    search_marks: [..] Text_Mark;
    search_current: int = -1;
    search_error: string;

    quick_open_path: Text_Edit;
    entry_mode: Entry_Mode; // the name being typed in the tree, if any
    entry_name: Text_Edit;
    entry_folder: string; // the folder the new entry goes in, or that holds the renamed one
    entry_key: u64; // names the editing row in the tree
    tree_list: *Node; // the file tree's list, to scroll it
    target_path: string; // the file or folder a context menu or the prompt acts on
    target_directory: bool;
    trash_folder: string; // where deleted files go; empty is the system's trash (tests name a folder)
    menu_actions: [32] Menu_Action; // what the menu bar's items of the native model run
    palette_runs: [EDITOR_COMMANDS.count] Palette_Run;
    theme_picks: [MAX_THEMES] Theme_Pick; // what the theme picker's lines run
    terminal: Term.Session; // the integrated terminal's shell and screen
    terminal_started: bool;
    terminal_ended: bool; // its shell exited: the next use starts another
    problems: [..] Problem; // the diagnostics of every open document, listed for the problems pane

    debugger: Debugger;
    language: Lsp.Client;
    token_types: [..] string; // the server's legend of semantic token types and modifiers
    token_modifiers: [..] string;
    hover: string;
    hover_doc: *Document;
    hover_cursor: int;
    rename_open: bool; // the rename prompt is showing at the caret
    rename_field: Text_Edit; // the new name being typed
    rename_popup: Popup;
    mouse_hover: Mouse_Hover; // what the pointer rests on
    hover_popup: Popup; // the hover text, as a popup at the caret
    hover_version: int;
    completion: Completion; // the open completion list and the request for the next
    back_path: string;
    back_cursor: int;
}

// Create the signals the widgets read. It needs the UI that will show them to be current.
init_state :: (ed: *Editor) {
    ed.dock = create_dock(ed.ui);
    ed.active = signal(0);
    ed.focus_group = signal(0);
    ed.groups = split_tree(0);

    for 0..MAX_GROUPS - 1 ed.shown[it] = signal(cast(u64) 0);

    ed.docs_rev = signal(0);
    ed.root_rev = signal(0);
    ed.tree_rev = signal(0);
    ed.expanded_rev = signal(0);
    ed.line_numbers = signal(ed.config.line_numbers);
    ed.status = signal("");
    ed.search_open = signal(false);
    ed.search_regex = signal(false);
    ed.query_rev = signal(0);
    ed.search_rev = signal(0);
    ed.quick_open_open = signal(false);
    ed.debug_prompt_open = signal(false);
    ed.prompt_kind = signal(Dialog_Kind.OPEN);
    ed.question = signal(Question.NONE);
    ed.entry_error = signal("");
    ed.entry_rev = signal(0);
    ed.popup_rev = signal(0);
    ed.tick = signal(0);
    ed.poll_rev = signal(0);
    init_debugger(ed);

    // The settings that are saved on exit follow the signals that change them.
    effect(ed, (ed: *Editor) {
        ed.config.line_numbers = get(ed.line_numbers);
    });

    // The poll of the watcher and the language server: one timer at a time, armed again by `poll_tick`.
    effect(ed, (ed: *Editor) {
        get(ed.poll_rev);

        if ed.next_poll > 0 after(ed.next_poll, handler(ed, poll_tick));
    });
}

// Start the editor on `root` (a directory) and open `file` if it is not empty. `ui` is the UI that
// will show it: pass it to `mount` or `run_app` with `build`. Pass `language = false` to leave
// the language server alone.
open_editor :: (ed: *Editor, ui: *UI_State, root: string, file: string = "", language: bool = true) {
    push_ui(ui);
    defer pop_ui();

    ed.ui = ui;
    ed.config_file = copy_string(config_path());
    load_settings(ed);
    ed.root = copy_string(root);
    set_theme(saved_theme(ed.config.theme));
    set_zoom(ui, ed.config.ui_zoom);
    init_state(ed);

    ed.watcher_initialized = init(*ed.watcher, on_file_change, ed);
    if ed.watcher_initialized {
        ed.watching = add_directories(*ed.watcher, root);
    }

    server := environment_variable("JAI_EDITOR_SERVER");
    if !server.count server = "jailsp";
    if !language set_status(ed, "Language features are off");
    else if server == "off" || !Lsp.start(*ed.language, server, root) set_status(ed, "jailsp not found: language features unavailable");
    else set_status(ed, "Starting jailsp");

    if file.count open_document(ed, file);
    if ed.config_problem.count set_status(ed, tprint("Settings not saved: %", ed.config_problem));

    restart_poll(ed);
}

// Read the settings from `ed.config_file` into `ed`.
load_settings :: (ed: *Editor) {
    config, problem := load_config(ed.config_file);

    ed.config = config;
    ed.config_problem = copy_string(problem);
}

// Write the settings, naming the folder the editor is on. Nothing is written when the file did not load at the start,
// since the settings in memory are then not the user's, or when it cannot be loaded now. Returns what kept the file
// from being written, in temporary storage; empty when nothing did.
save_settings :: (ed: *Editor) -> problem: string {
    if ed.config_problem.count return ed.config_problem;

    last := ed.config.last_root;

    ed.config.last_root = ed.root;
    problem := save_config(ed.config, ed.config_file);

    ed.config.last_root = last;

    return problem;
}

// Release everything the editor owns outside the UI. Free the UI first: its widgets point at the
// documents and are taken down with it.
close_editor :: (ed: *Editor) {
    Lsp.stop(*ed.language);
    free_debugger(ed);
    free(ed.hover);
    free(ed.back_path);
    free(ed.replace_asked);
    free_completion(ed);
    free(*ed.rename_field);
    free_mouse_hover(ed);

    if ed.watcher_initialized deinit(*ed.watcher);

    unsaved := save_settings(ed);

    // The window is gone by now, so this goes to the terminal.
    if unsaved.count log_error("Settings not saved: %", unsaved);

    free(*ed.groups);

    for ed.docs release_document(it);
    for ed.retired release_document(it);

    array_free(ed.docs);
    array_free(ed.retired);
    clear_tree(ed);
    array_free(ed.tree);
    for ed.expanded free(it.data);

    array_free(ed.expanded);
    array_free(ed.search_marks);

    for ed.problems {
        free(it.message.data);
        free(it.file.data);
    }

    array_free(ed.problems);
    if ed.terminal_started Term.close_session(*ed.terminal);

    free(ed.target_path.data);
    free(*ed.search_query);
    free(*ed.quick_open_path);
    free(*ed.entry_name);
    free(ed.entry_folder.data);
    free(ed.config_file.data);
    free(ed.config_problem.data);
    free(ed.root.data);
    free(ed.search_error.data);
    for ed.token_types free(it.data);
    for ed.token_modifiers free(it.data);

    array_free(ed.token_types);
    array_free(ed.token_modifiers);
    free_json(*ed.config);
}

// Add one to a counter signal: the cheapest way to say "this changed" for state that is not a value.
bump :: (counter: *Signal(int)) {
    if counter set(counter, peek(counter) + 1);
}

// Make the editor's UI current, unless it is already. Pair with `leave_ui`.
enter_ui :: (ed: *Editor) -> bool {
    if context.ui == ed.ui return false;

    push_ui(ed.ui);

    return true;
}

leave_ui :: (entered: bool) {
    if entered pop_ui();
}

// The document being edited, or null when none is open. Inside a binding it depends on which one.
active_document :: (ed: *Editor) -> *Document {
    get(ed.docs_rev);
    index := get(ed.active);
    if index < 0 || index >= ed.docs.count return null;

    return ed.docs[index];
}

// The open document with this id, or null.
find_document :: (ed: *Editor, id: u64) -> *Document {
    for ed.docs if it.id == id return it;

    return null;
}

// Whether the document has a tab in `group`.
in_group :: (doc: *Document, group: int) -> bool {
    return (doc.sides & (1 << group)) != 0;
}

// The view of the document in `group`: its own caret, selection and scroll position over the shared text. A group's
// first view is made when it is asked for.
view_in :: (doc: *Document, group: int) -> *Text_Edit {
    if group <= 0 return *doc.edit;

    while doc.views.count < group array_add(*doc.views, cast(*Text_Edit) null);

    if !doc.views[group - 1] {
        view := New(Text_Edit);
        share_text(view, *doc.edit);
        doc.views[group - 1] = view;
    }

    return doc.views[group - 1];
}

// The view the editor acts on: the one in the group that last had the keyboard for this document.
view :: (doc: *Document) -> *Text_Edit {
    return view_in(doc, doc.side);
}

// Whether the document has changes that are not on disk.
is_dirty :: (doc: *Document) -> bool {
    return doc.edit.buffer.version != doc.saved_version;
}

// Tell the widgets that watch `doc` what its text and caret are now. Call it after a change that did
// not come through the editor widget; the widget calls it itself after every event it handles.
sync_doc :: (doc: *Document) {
    if !doc.version return;

    doc.close_armed = doc.close_armed && is_dirty(doc);
    line, col := caret_position(view(doc));

    set(doc.version, doc.edit.buffer.version);
    set(doc.dirty, is_dirty(doc));
    set(doc.caret, Doc_Caret.{ line, col });
}

// Select the bytes `start` to `end` of the document and show them.
select_range :: (doc: *Document, start: int, end: int) {
    move_caret(view(doc), start);
    move_caret(view(doc), end, true);
    sync_doc(doc);
}

// Open `path` in a tab (or switch to it). A path that does not exist opens an empty document that
// is created when saved. Returns the document.
open_document :: (ed: *Editor, path: string) -> *Document {
    full := path;
    if !is_absolute(path) full = tprint("%/%", ed.root, path);

    full = absolute_path(full);

    for doc, i: ed.docs {
        if doc.path == full {
            show_document(ed, i);
            return doc;
        }
    }

    text, ok := read_entire_file(full);

    // What is there and cannot be read is not a new file.
    if !ok && file_exists(full) {
        set_status(ed, tprint("Could not read %", full));
        return null;
    }

    entered := enter_ui(ed);

    defer leave_ui(entered);

    doc := New(Document);

    ed.next_doc_id += 1;
    doc.id = ed.next_doc_id;
    doc.path = copy_string(full);
    doc.name = copy_string(file_name_of(full));
    doc.sides = 1 << peek(ed.focus_group);
    doc.side = peek(ed.focus_group);

    doc.scope = scope();
    push_scope(doc.scope);
    doc.version = signal(0);
    doc.dirty = signal(false);
    doc.caret = signal(Doc_Caret.{});
    doc.diagnostics_rev = signal(0);
    pop_scope();

    if ok {
        set_contents(*doc.edit, text);
        note_disk(doc, text);
        free(text.data);
    } else {
        set_status(ed, tprint("New file %", full));
    }

    doc.saved_version = doc.edit.buffer.version;
    sync_doc(doc);
    array_add(*ed.docs, doc);
    restore_breakpoints(ed, doc);
    bump(ed.docs_rev);
    show_document(ed, ed.docs.count - 1);

    return doc;
}

// Keep the open documents of every group in the configuration. Call it with `save_layout`, with the UI alive.
save_group_files :: (ed: *Editor) {
    free_json(*ed.config.group_files);
    free(ed.config.files_root.data);
    ed.config.files_root = copy_string(ed.root);

    entries: [..] Group_Files;

    for group: split_leaves(*ed.groups) {
        entry := array_add(*entries);
        entry.group = group;

        files: [..] string;

        for ed.docs {
            if !it.path.count || !in_group(it, group) continue;

            relative, inside := Fs.relative_to(it.path, ed.root);
            name := copy_string(ifx inside then relative else it.path);

            array_add(*files, name);
            if peek(ed.shown[group]) == it.id entry.active = copy_string(name);
        }

        entry.files = files;
    }

    ed.config.group_files = entries;
    save_breakpoints(ed);
}

// Open the documents the configuration kept in each group of the restored split. A file that is gone is skipped, a group
// left with no tab closes (so a configuration without files, or saved for another folder, gives one group), and the first
// group has the keyboard.
restore_documents :: (ed: *Editor) {
    before := active_document(ed);

    // A file opened before the split was loaded may be on a group the split does not have.
    for doc, index: ed.docs {
        for group: 0..MAX_GROUPS - 1 {
            if !split_has(*ed.groups, group) doc.sides &= ~(1 << group);
        }

        if !doc.sides show_document(ed, index, split_leaves(*ed.groups)[0]);
    }

    restore_saved_breakpoints(ed);

    if ed.config.group_files.count && absolute_path(ed.config.files_root) == absolute_path(ed.root) {
        for entry: ed.config.group_files {
            if !split_has(*ed.groups, entry.group) continue;

            set(ed.focus_group, entry.group);

            active: *Document;

            for file: entry.files {
                full := ifx is_absolute(file) then file else tprint("%/%", ed.root, file);

                if !file_exists(full) continue;

                doc := open_document(ed, full);

                if !doc continue;

                if !in_group(doc, entry.group) {
                    for ed.docs if it == doc show_document(ed, it_index, entry.group);
                }

                if file == entry.active active = doc;
            }

            if active {
                for ed.docs if it == active show_document(ed, it_index, entry.group);
            }
        }
    }

    leaves: [..] int;
    leaves.allocator = temp;
    for split_leaves(*ed.groups) array_add(*leaves, it);

    for leaves close_if_empty(ed, it);

    first := split_leaves(*ed.groups)[0];

    set(ed.focus_group, first);

    // A file named on the command line stays the one in front.
    shown := find_document(ed, peek(ed.shown[first]));
    if before shown = before;

    if shown {
        for ed.docs if it == shown show_document(ed, it_index);
    }
}

// Remember what the file of `doc` holds, to see later whether someone else changed it.
note_disk :: (doc: *Document, text: string) {
    free(doc.disk_text);
    doc.disk_text = copy_string(text);
    doc.on_disk = true;
}

// Whether writing `doc` would lose a change made to its file by someone else: the file exists and
// does not hold what was last read or written, nor what would be written. A file that is gone has
// nothing to lose.
changed_outside :: (doc: *Document) -> bool {
    if !doc.path.count || !file_exists(doc.path) return false;

    text, ok := read_entire_file(doc.path);

    if !ok return true;

    defer free(text.data);

    if text == contents(*doc.edit) return false;

    return !doc.on_disk || text != doc.disk_text;
}

// Write the active document to disk. When its file changed outside the editor, ask first and
// return false.
save_document :: (ed: *Editor) -> bool {
    doc := active_document(ed);
    if !doc return false;

    if !doc.path.count {
        set_status(ed, "This file has no path to save to");
        return false;
    }

    if changed_outside(doc) {
        ask_save_over(ed, doc);
        return false;
    }

    return write_document(ed, doc);
}

// Write `doc` over whatever its file holds.
write_document :: (ed: *Editor, doc: *Document) -> bool {
    text := contents(*doc.edit);

    // What the file held before is what the debugged program was built from.
    if debugging(ed) remember_built(ed, doc.path);

    if !write_entire_file(doc.path, text) {
        set_status(ed, tprint("Could not save %", doc.path));
        return false;
    }

    note_disk(doc, text);
    doc.saved_version = doc.edit.buffer.version;
    sync_doc(doc);
    sync_language(ed);
    if doc.lsp_version >= 0 Lsp.send(*ed.language, "textDocument/didSave", tprint("{\"textDocument\":{\"uri\":%}}", Lsp.quote(Lsp.uri(doc.path))));

    set_status(ed, tprint("Saved %", doc.name));
    mark_tree_dirty(ed);

    return true;
}

// Take the file's text in place of the document's.
reload_document :: (ed: *Editor, doc: *Document) {
    text, ok := read_entire_file(doc.path);

    if !ok {
        set_status(ed, tprint("Could not read %", doc.path));
        return;
    }

    defer free(text.data);

    replace_text(ed, doc, text);
    set_status(ed, tprint("Reloaded %", doc.name));
}

// Put the file's `text` in `doc`, keeping each view's caret where it was and each breakpoint on its line.
replace_text :: (ed: *Editor, doc: *Document, text: string) {
    note_disk(doc, text);

    if text != contents(*doc.edit) {
        cursors: [..] int;
        cursors.allocator = temp;
        array_add(*cursors, doc.edit.cursor);

        for view: doc.views array_add(*cursors, ifx view then view.cursor else 0);

        old := copy_string(contents(*doc.edit),, temp);
        breakpoints := breakpoints_of(ed, doc.path);

        set_contents(*doc.edit, text);
        move_caret(*doc.edit, on_character(text, cursors[0]));

        for view, index: doc.views if view move_caret(view, on_character(text, cursors[index + 1]));

        move_breakpoints(ed, doc, old, breakpoints);
    }

    doc.saved_version = doc.edit.buffer.version;
    sync_doc(doc);
}

// The offset of the character of `text` that byte `at` is in, or of its end.
on_character :: (text: string, at: int) -> int {
    at = clamp(at, 0, text.count);

    while at > 0 && at < text.count && (text[at] & 0xC0) == 0x80 at -= 1;

    return at;
}

// --- Questions before something is lost ---

ask_save_over :: (ed: *Editor, doc: *Document) {
    ed.asked_doc = doc.id;
    set(ed.question, Question.SAVE_OVER);
}

// The window is being closed. True when nothing would be lost; otherwise ask, and keep it open.
may_close_window :: (ed: *Editor) -> bool {
    for ed.docs if is_dirty(it) {
        set(ed.question, Question.CLOSE_UNSAVED);
        return false;
    }

    return true;
}

// "Save all": write every changed document, then close. A document whose file changed outside is
// asked about instead, and one that cannot be written keeps the window open.
save_all_and_close :: (ed: *Editor) {
    set(ed.question, Question.NONE);

    for ed.docs {
        if !is_dirty(it) continue;

        if it.path.count && changed_outside(it) {
            show_document(ed, it_index);
            ask_save_over(ed, it);
            return;
        }

        if !it.path.count || !write_document(ed, it) {
            show_document(ed, it_index);
            set_status(ed, tprint("Could not save %, so the editor stays open", it.name));
            return;
        }
    }

    close(ed.ui, MAIN_WINDOW);
}

discard_and_close :: (ed: *Editor) {
    set(ed.question, Question.NONE);
    close(ed.ui, MAIN_WINDOW);
}

// The answer to "the file changed outside": overwrite it, or take its text.
answer_save_over :: (ed: *Editor, overwrite: bool) {
    set(ed.question, Question.NONE);

    for ed.docs if it.id == ed.asked_doc {
        if overwrite write_document(ed, it);
        else reload_document(ed, it);

        return;
    }
}

// Close the active tab; a document with unsaved changes asks for a second request. The document is
// kept until the frame that takes its widgets down has run: see `reap_documents`.
close_active :: (ed: *Editor) {
    doc := active_document(ed);
    if !doc return;

    // A document shown on both sides keeps its other tab.
    if close_tab_of_group(ed, doc) return;

    if is_dirty(doc) && (!doc.close_armed || doc.armed_version != doc.edit.buffer.version) {
        doc.close_armed = true;
        doc.armed_version = doc.edit.buffer.version;
        set_status(ed, tprint("% has unsaved changes: close again to discard them", doc.name));
        return;
    }

    close_document(ed, doc);
}

// Close `doc` whatever state it is in, and keep the same tab shown when it was another one.
close_document :: (ed: *Editor, doc: *Document) {
    index := -1;

    for ed.docs if it == doc index = it_index;

    if index < 0 return;

    if doc.lsp_version >= 0 {
        Lsp.cancel_document(*ed.language, Lsp.uri(doc.path));
        Lsp.send(*ed.language, "textDocument/didClose", tprint("{\"textDocument\":{\"uri\":%}}", Lsp.quote(Lsp.uri(doc.path))));
    }

    clear_language_popup(ed);
    remember_breakpoints(ed, doc);

    array_ordered_remove_by_index(*ed.docs, index);

    if doc.path.count && debugging(ed) send_breakpoints(ed, doc.path);

    doc.retired_at = ed.ui.reactive.flush_id;
    array_add(*ed.retired, doc);
    bump(ed.docs_rev);

    for group: 0..MAX_GROUPS - 1 {
        if !in_group(doc, group) continue;

        leave_group(ed, doc, group, index);
        close_if_empty(ed, group);
    }

    doc.sides = 0;
    refresh_active(ed);
}

// Take the tab of `doc` out of `group`, which shows its nearest tab to the left, or the first it has left. `index` is
// where `doc` was in the list, when it has left it.
leave_group :: (ed: *Editor, doc: *Document, group: int, index: int) {
    doc.sides &= ~(1 << group);

    // The caret in use is that of a group that still has the document.
    if doc.side == group for 0..MAX_GROUPS - 1 if in_group(doc, it) {
        doc.side = it;
        break;
    }

    if peek(ed.shown[group]) != doc.id return;

    next: u64;

    for ed.docs if it != doc && in_group(it, group) && (it_index < index || !next) next = it.id;

    set(ed.shown[group], next);
}

// A group that has just lost its last tab closes and the split around it collapses, so the group beside it takes the
// room. The keyboard goes to that group when the closed one had it. The last group stays.
close_if_empty :: (ed: *Editor, group: int) {
    if group_has_documents(ed, group) return;

    next := split_remove(*ed.groups, group);

    if next >= 0 && peek(ed.focus_group) == group set(ed.focus_group, next);
}

// Show the document at `index` of `ed.docs` in `group` and give that group the keyboard. Without a group it is the one that
// has the keyboard, or the side the document is on. Every place that picks a tab comes here.
show_document :: (ed: *Editor, index: int, group: int = -1) {
    if index < 0 || index >= ed.docs.count return;

    doc := ed.docs[index];
    before := active_document(ed);
    target := group;

    if target < 0 {
        target = peek(ed.focus_group);

        if !in_group(doc, target) {
            for split_leaves(*ed.groups) if in_group(doc, it) {
                target = it;
                break;
            }
        }
    }

    doc.sides |= 1 << target;
    doc.side = target;

    set(ed.shown[target], doc.id);
    set(ed.focus_group, target);
    set(ed.active, index);

    // A popup belongs to the text it was made for.
    if before != doc clear_language_popup(ed);
}

// Make `ed.active` the document the focused group shows. The documents may have moved in the list.
refresh_active :: (ed: *Editor) {
    group := peek(ed.focus_group);
    id := peek(ed.shown[group]);

    for ed.docs if it.id == id {
        set(ed.active, it_index);
        return;
    }

    // The focused group shows nothing: another group's document has the keyboard, or there is none.
    for other: split_leaves(*ed.groups) {
        shown := peek(ed.shown[other]);

        for ed.docs if it.id == shown {
            set(ed.focus_group, other);
            set(ed.active, it_index);
            return;
        }
    }

    set(ed.active, 0);
}

group_has_documents :: (ed: *Editor, group: int) -> bool {
    for ed.docs if in_group(it, group) return true;

    return false;
}

// A new empty group on the side `zone` names of `group`, with the keyboard. Returns its number, or -1 when there are
// already as many groups as there can be.
add_group :: (ed: *Editor, group: int, zone: Drop_Zone) -> int {
    fresh := -1;

    for 0..MAX_GROUPS - 1 if !split_has(*ed.groups, it) {
        fresh = it;
        break;
    }

    if fresh < 0 || !split_leaf(*ed.groups, group, zone, fresh) {
        set_status(ed, tprint("At most % editor groups fit", MAX_GROUPS));
        return -1;
    }

    set(ed.focus_group, fresh);

    return fresh;
}

// Open a group beside the one that has the keyboard, on the side `zone` names, and show the active document in it as well:
// the tab stays where it is, and both groups edit the same text.
split_active :: (ed: *Editor, zone: Drop_Zone) {
    fresh := add_group(ed, peek(ed.focus_group), zone);

    if fresh < 0 return;

    doc := active_document(ed);

    if doc for ed.docs if it == doc show_document(ed, it_index, fresh);
}

// Split the group that has the keyboard: the new group is on its right.
split_editor :: (ed: *Editor) {
    split_active(ed, .RIGHT);
}

// Split the group that has the keyboard: the new group is under it.
split_editor_down :: (ed: *Editor) {
    split_active(ed, .BOTTOM);
}

documents_in :: (ed: *Editor, group: int) -> int {
    count := 0;

    for ed.docs if in_group(it, group) count += 1;

    return count;
}

// Send the active tab to the next group, the one after the group that has the keyboard in the split's order, or to a new
// group on its right when there is only one.
move_to_other_group :: (ed: *Editor) {
    doc := active_document(ed);

    if !doc return;

    groups := split_leaves(*ed.groups);
    from := peek(ed.focus_group);
    to := from;

    for groups if it == from to = groups[(it_index + 1) % groups.count];

    if to == from to = add_group(ed, from, .RIGHT);

    if to >= 0 move_tab(ed, doc, from, to);
}

// Move the tab of `doc` from group `from` to group `to`. The document stays in the other groups that show it. A group left
// with no tab closes.
move_tab :: (ed: *Editor, doc: *Document, from: int, to: int) {
    for ed.docs if it == doc show_document(ed, it_index, to);

    if from != to && in_group(doc, from) {
        index := 0;

        for ed.docs if it == doc index = it_index;

        leave_group(ed, doc, from, index);
        close_if_empty(ed, from);
    }

    bump(ed.docs_rev);
}

// Move the tab of `doc` from the group `from` to `group`, in front of the tab `before` (0: after the last one of that group).
// A tab dragged inside its strip keeps its group and only changes place.
drop_document :: (ed: *Editor, doc: *Document, from: int, group: int, before: u64) {
    if from != group move_tab(ed, doc, from, group);
    else for ed.docs if it == doc show_document(ed, it_index, group);

    place_document(ed, doc, before);
}

// A tab dropped on the text of `group`: in the middle it joins the group; on an edge it gets a group of its own beside
// this one, on that side.
drop_on_group :: (ed: *Editor, doc: *Document, from: int, group: int, zone: Drop_Zone) {
    target := group;

    if zone != .CENTER {
        // The only tab of a group dropped on its own edge has nothing left to split from.
        if from == group && documents_in(ed, group) == 1 return;

        target = add_group(ed, group, zone);

        if target < 0 return;
    }

    drop_document(ed, doc, from, target, 0);
}

// Move `doc` in the tab order to the front of the tab `before`, or after the last tab of its group when `before` is 0.
place_document :: (ed: *Editor, doc: *Document, before: u64) {
    from := -1;

    for ed.docs if it == doc from = it_index;

    if from < 0 || doc.id == before return;

    array_ordered_remove_by_index(*ed.docs, from);

    at := ed.docs.count;

    if before {
        for ed.docs if it.id == before at = it_index;
    } else {
        at = 0;

        for ed.docs if in_group(it, doc.side) at = it_index + 1;
    }

    array_insert_at(*ed.docs, doc, at);
    bump(ed.docs_rev);
    refresh_active(ed);
}

// Close the group that has the keyboard. Its tabs go to the group that takes its room. The last group stays.
close_group :: (ed: *Editor) {
    group := peek(ed.focus_group);
    beside := split_remove(*ed.groups, group);

    if beside < 0 return;

    for doc, index: ed.docs {
        if !in_group(doc, group) continue;

        if !in_group(doc, beside) show_document(ed, index, beside);

        leave_group(ed, doc, group, index);
    }

    bump(ed.docs_rev);
    set(ed.focus_group, beside);
    refresh_active(ed);
}

// Take the tab of the active document out of the group that has the keyboard, when another group shows it too. Returns
// whether it did.
close_tab_of_group :: (ed: *Editor, doc: *Document) -> bool {
    group := peek(ed.focus_group);
    other := -1;

    for 0..MAX_GROUPS - 1 if it != group && in_group(doc, it) {
        other = it;
        break;
    }

    if other < 0 || !in_group(doc, group) return false;

    index := 0;

    for ed.docs if it == doc index = it_index;

    leave_group(ed, doc, group, index);
    doc.side = other;
    bump(ed.docs_rev);
    set(ed.focus_group, group);
    close_if_empty(ed, group);
    refresh_active(ed);

    return true;
}

// Close every tab but the active one that has no unsaved changes.
close_others :: (ed: *Editor) {
    keep := active_document(ed);
    kept := 0;

    for < ed.docs {
        if it == keep continue;

        if is_dirty(it) kept += 1;
        else close_document(ed, it);
    }

    if kept set_status(ed, tprint("% tabs with unsaved changes stay open", kept));
}

// Close every tab that has no unsaved changes.
close_all :: (ed: *Editor) {
    kept := 0;

    for < ed.docs {
        if is_dirty(it) kept += 1;
        else close_document(ed, it);
    }

    if kept set_status(ed, tprint("% tabs with unsaved changes stay open", kept));
}

// Free the documents that were closed before the last flush: by now the widgets that showed them
// are gone.
reap_documents :: (ed: *Editor) {
    i := 0;

    while i < ed.retired.count {
        doc := ed.retired[i];

        if doc.retired_at >= ed.ui.reactive.flush_id {
            i += 1;
            continue;
        }

        array_ordered_remove_by_index(*ed.retired, i);
        free(doc.scope);
        release_document(doc);
    }
}

// Show `text` in the status line.
set_status :: (ed: *Editor, text: string) {
    set(ed.status, text);
}

// Replace the search text.
set_search_query :: (ed: *Editor, text: string) {
    set_contents(*ed.search_query, text);
    bump(ed.query_rev);
}

#scope_module

// Find the matches of the search text in the document and keep them in `ed.search_marks`.
update_search :: (ed: *Editor, doc: *Document) {
    query := contents(*ed.search_query);

    array_reset(*ed.search_marks);
    free(ed.search_error.data);
    ed.search_error = string.{};
    ed.search_current = -1;
    if !query.count return;

    text := contents(*doc.edit);
    mark_color := with_alpha(theme().warning, 0.35);

    if get(ed.search_regex) {
        re, error_ok := Re.compile(query);
        ok := error_ok.kind == .NONE;

        if !ok {
            ed.search_error = copy_string("invalid regex");
            return;
        }

        defer Re.free(*re);
        found := Re.find_all(*re, text);

        defer array_free(found);

        for found {
            if it.end > it.start && ed.search_marks.count < MAX_MATCHES array_add(*ed.search_marks, .{ start = it.start, end = it.end, color = mark_color });
        }
    } else {
        at := 0;

        while at >= 0 && ed.search_marks.count < MAX_MATCHES {
            at = find_text(*doc.edit.buffer, query, at);
            if at < 0 break;

            array_add(*ed.search_marks, .{ start = at, end = at + query.count, color = mark_color });
            at += query.count;
        }
    }
}

MAX_MATCHES :: 5000;

// Select the next or previous match relative to the current selection, wrapping at the ends.
step_match :: (ed: *Editor, doc: *Document, direction: int) {
    if !ed.search_marks.count return;

    start, end := selection_range(view(doc));
    chosen := -1;

    if direction > 0 {
        for ed.search_marks if it.start >= end && it.start != start {
            chosen = it_index;
            break;
        }

        if chosen < 0 chosen = 0;
    } else {
        for < ed.search_marks if it.start < start {
            chosen = it_index;
            break;
        }

        if chosen < 0 chosen = ed.search_marks.count - 1;
    }

    mark := ed.search_marks[chosen];

    select_range(doc, mark.start, mark.end);
    ed.search_current = chosen;
}

// Free what a document owns. Its signals are not touched: they die with the UI, or with `free`
// of its scope.
release_document :: (doc: *Document) {
    free(doc.lsp_text);
    free(doc.disk_text);
    free_semantic(doc);
    free_json(*doc.diagnostics);
    array_free(doc.diagnostic_marks);

    for view: doc.views if view {
        free(view);
        free(cast(*void) view);
    }

    array_free(doc.views);
    free(*doc.edit);
    free(doc.path.data);
    free(doc.name.data);
    free(doc);
}

is_absolute :: (path: string) -> bool {
    if !path.count return false;
    if path.data[0] == #char "/" return true;
    return path.count > 2 && path.data[1] == #char ":";
}

file_name_of :: (path: string) -> string {
    i := path.count - 1;
    while i >= 0 && path.data[i] != #char "/" && path.data[i] != #char "\\" i -= 1;
    return string.{ path.count - i - 1, path.data + i + 1 };
}

// A hash of `text` mixed with `seed`, for the keys of `each`.
hash_text :: (text: string, seed: u64 = 5381) -> u64 {
    hash := seed;
    i := 0;

    while i < text.count {
        hash = hash * 33 + text.data[i];
        i += 1;
    }

    return hash;
}

is_expanded :: (ed: *Editor, path: string) -> bool {
    for ed.expanded if it == path return true;
    return false;
}

toggle_directory :: (ed: *Editor, path: string) {
    for ed.expanded {
        if it == path {
            free(it.data);
            remove it;
            bump(ed.expanded_rev);
            mark_tree_dirty(ed);

            return;
        }
    }

    array_add(*ed.expanded, copy_string(path));
    bump(ed.expanded_rev);
    mark_tree_dirty(ed);
}

clear_tree :: (ed: *Editor) {
    for ed.tree {
        free(it.path.data);
        free(it.name.data);
    }

    array_reset(*ed.tree);
}

// The tree rows are listed again before the next frame lays them out.
mark_tree_dirty :: (ed: *Editor) {
    ed.tree_dirty = true;
    bump(ed.tree_rev);
}

rebuild_tree :: (ed: *Editor) {
    ed.tree_dirty = false;
    clear_tree(ed);
    list_directory(ed, ed.root, 0);
}

list_directory :: (ed: *Editor, directory: string, depth: int) {
    found: [..] Tree_Entry;
    found.allocator = temp;
    visit_files(directory, false, *found, collect_entry, true, true, false, false);
    quick_sort(found, compare_entries);

    for found {
        entry := it;

        // The renamed entry's name is typed where it was; what a renamed folder holds stays below it.
        if ed.entry_mode == .RENAME && entry.path == ed.target_path {
            array_add(*ed.tree, .{ depth = depth, is_directory = entry.is_directory, editing = true });

            if entry.is_directory && is_expanded(ed, entry.path) list_directory(ed, entry.path, depth + 1);

            continue;
        }

        entry.path = copy_string(entry.path);
        entry.name = copy_string(entry.name);
        entry.depth = depth;
        array_add(*ed.tree, entry);

        if entry.is_directory && is_expanded(ed, entry.path) list_directory(ed, entry.path, depth + 1);
    }

    // A new entry's name is typed at the bottom of its folder, after everything the folder shows.
    if (ed.entry_mode == .NEW_FILE || ed.entry_mode == .NEW_FOLDER) && directory == ed.entry_folder {
        array_add(*ed.tree, .{ depth = depth, is_directory = ed.entry_mode == .NEW_FOLDER, editing = true });
    }
}

collect_entry :: (info: *File_Visit_Info, found: *[..] Tree_Entry) {
    if info.short_name.count == 0 || info.short_name.data[0] == #char "." return;

    entry: Tree_Entry;
    entry.path = copy_string(info.full_name,, temp);
    entry.name = copy_string(info.short_name,, temp);
    entry.is_directory = info.is_directory;
    array_add(found, entry);
}

// Directories first, then by name.
compare_entries :: (a: Tree_Entry, b: Tree_Entry) -> int {
    if a.is_directory != b.is_directory return ifx a.is_directory then -1 else 1;
    return compare_names(a.name, b.name);
}

compare_names :: (a: string, b: string) -> int {
    n := min(a.count, b.count);

    for 0..n - 1 {
        x := to_lower(a.data[it]);
        y := to_lower(b.data[it]);
        if x != y return ifx x < y then -1 else 1;
    }

    return a.count - b.count;
}

on_file_change :: (watcher: *File_Watcher(Editor), change: *File_Change, ed: *Editor) {
    mark_tree_dirty(ed);

    // A document that is open and unchanged follows the file on disk.
    for ed.docs {
        if it.path != change.full_path || is_dirty(it) continue;

        text, ok := read_entire_file(it.path);
        if !ok continue;

        defer free(text.data);

        if text != contents(*it.edit) replace_text(ed, it, text);
        else note_disk(it, text);
    }
}

// Which of the watcher and the language server need polling, and how soon.
plan_poll :: (ed: *Editor) {
    ed.next_poll = 0;

    if ed.watching ed.next_poll = ed.watch_wait;
    if ed.language.running || debugging(ed) ed.next_poll = LANGUAGE_POLL_SECONDS;
}

// There is no operating-system wakeup for the watcher or the pipes of the language server, so a
// timer asks them. It runs again only while one of them is there to ask.
poll_tick :: (ed: *Editor) {
    ready, failed, running := ed.language.ready, ed.language.failed, ed.language.running;

    reap_documents(ed);
    poll_language(ed);
    poll_debugger(ed);

    if ed.watching {
        changed, needs_wait, wait_seconds := process_changes(*ed.watcher);
        if changed mark_tree_dirty(ed);

        ed.watch_wait = ifx needs_wait then max(wait_seconds, 0.05) else WATCH_POLL_SECONDS;
    }

    plan_poll(ed);
    bump(ed.poll_rev);

    if ed.language.ready != ready || ed.language.failed != failed || ed.language.running != running bump(ed.tick);
}

// Plan the next poll from what is running now, and show the new state.
restart_poll :: (ed: *Editor) {
    plan_poll(ed);
    bump(ed.poll_rev);
    bump(ed.tick);
}

WATCH_POLL_SECONDS :: 0.5;
LANGUAGE_POLL_SECONDS :: 0.03;

// `path` without its last component ("." when it has none).
parent_directory :: (path: string) -> string {
    i := path.count - 1;
    while i >= 0 && path.data[i] != #char "/" && path.data[i] != #char "\\" i -= 1;
    if i < 0 return ".";
    if i == 0 return "/";

    return string.{ i, path.data };
}

// `path` made absolute against the working directory.
absolute_path :: (path: string) -> string {
    push_allocator(temp);
    canonical, ok := get_absolute_path(path);
    if ok return canonical;
    if is_absolute(path) return path;

    cwd := get_working_directory();
    if path == "." return cwd;

    return tprint("%/%", cwd, path);
}
