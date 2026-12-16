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
#import "Extensions/Json";
#import "Extensions/Environment";
#import "Extensions/Text_Buffer";

Lsp :: #import,dir "lsp";
Str :: #import "String";
Fmt :: #import "Extensions/Jai_Format";

Re :: #import "Extensions/Regex";

#load "config.jai";
#load "highlight.jai";
#load "language.jai";
#load "native.jai";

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
    edit: Text_Edit;
    saved_version: int; // the buffer version that is on disk
    lsp_version: int = -1;
    lsp_text: string;
    diagnostics: Json_Value;
    diagnostic_version: int = -1;
    diagnostic_marks: [..] Text_Mark;
    close_armed: bool; // closing a document with unsaved changes needs a second request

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
}

// Everything the editor shows and remembers.
Editor :: struct {
    ui: *UI_State;
    config: Config;
    config_file: string;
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
    sidebar: *Signal(float);
    line_numbers: *Signal(bool);
    status: *Signal(string);
    search_open: *Signal(bool);
    search_regex: *Signal(bool);
    query_rev: *Signal(int); // the search text changed
    search_rev: *Signal(int); // the matches were found again
    quick_open_open: *Signal(bool);
    prompt_kind: *Signal(Dialog_Kind);
    popup_rev: *Signal(int); // the hover or completion popups changed
    filter_rev: *Signal(int); // the completion filter changed
    tick: *Signal(int); // arms the next poll
    pane_key: *Memo(u64); // which document the pane shows, and how

    search_query: Text_Edit;
    search_marks: [..] Text_Mark;
    search_current: int = -1;
    search_error: string;

    quick_open_path: Text_Edit;

    language: Lsp.Client;
    hover: string;
    hover_doc: *Document;
    hover_cursor: int;
    hover_version: int;
    completions: Json_Value;
    completion_doc: *Document;
    completion_version: int;
    completion_start: int;
    completion_end: int;
    completion_filter: Text_Edit;
    completion_shown: [..] int; // indexes into `completions.items` that pass the filter
    back_path: string;
    back_cursor: int;
}

// Create the signals the widgets read. It needs the UI that will show them to be current.
init_state :: (ed: *Editor) {
    ed.active = create_signal(0);
    ed.docs_rev = create_signal(0);
    ed.root_rev = create_signal(0);
    ed.tree_rev = create_signal(0);
    ed.expanded_rev = create_signal(0);
    ed.sidebar = create_signal(ed.config.sidebar_width);
    ed.line_numbers = create_signal(ed.config.line_numbers);
    ed.status = create_signal("");
    ed.search_open = create_signal(false);
    ed.search_regex = create_signal(false);
    ed.query_rev = create_signal(0);
    ed.search_rev = create_signal(0);
    ed.quick_open_open = create_signal(false);
    ed.prompt_kind = create_signal(Dialog_Kind.OPEN);
    ed.popup_rev = create_signal(0);
    ed.filter_rev = create_signal(0);
    ed.tick = create_signal(0);

    // The settings that are saved on exit follow the signals that change them.
    create_effect(ed, (ed: *Editor) {
        ed.config.sidebar_width = get(ed.sidebar);
        ed.config.line_numbers = get(ed.line_numbers);
    });

    // The poll of the watcher and the language server: one timer at a time, armed again by `poll_tick`.
    create_effect(ed, (ed: *Editor) {
        get(ed.tick);

        if ed.next_poll > 0 after(ed.next_poll, handler(ed, poll_tick));
    });
}

// Start the editor on `root` (a directory) and open `file` if it is not empty. `ui` is the UI that
// will show it: pass it to `mount` or `run_app_with` with `build`. Pass `language = false` to leave
// the language server alone.
open_editor :: (ed: *Editor, ui: *UI_State, root: string, file: string = "", language: bool = true) {
    push_ui(ui);
    defer pop_ui();

    ed.ui = ui;
    ed.config_file = copy_string(config_path());
    ed.config = load_config(ed.config_file);
    ed.root = copy_string(root);
    set_theme(default_theme(ifx ed.config.theme == "light" then Theme_Mode.LIGHT else Theme_Mode.DARK));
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

    plan_poll(ed);
    bump(ed.tick);
}

// Release everything the editor owns outside the UI. Free the UI first: its widgets point at the
// documents and are taken down with it.
close_editor :: (ed: *Editor) {
    Lsp.stop(*ed.language);
    free(ed.hover);
    free(ed.back_path);
    free_json(*ed.completions);
    free(*ed.completion_filter);
    array_free(ed.completion_shown);

    if ed.watcher_initialized deinit(*ed.watcher);

    ed.config.last_root = ed.root;
    save_config(ed.config, ed.config_file);
    ed.config.last_root = string.{};

    for ed.docs release_document(it);
    for ed.retired release_document(it);

    array_free(ed.docs);
    array_free(ed.retired);
    clear_tree(ed);
    array_free(ed.tree);
    for ed.expanded free(it.data);

    array_free(ed.expanded);
    array_free(ed.search_marks);
    free(*ed.search_query);
    free(*ed.quick_open_path);
    free(ed.config_file.data);
    free(ed.root.data);
    free(ed.search_error.data);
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

// Whether the document has changes that are not on disk.
is_dirty :: (doc: *Document) -> bool {
    return doc.edit.buffer.version != doc.saved_version;
}

// Tell the widgets that watch `doc` what its text and caret are now. Call it after a change that did
// not come through the editor widget; the widget calls it itself after every event it handles.
sync_doc :: (doc: *Document) {
    if !doc.version return;

    doc.close_armed = doc.close_armed && is_dirty(doc);
    line, col := caret_position(*doc.edit);

    set(doc.version, doc.edit.buffer.version);
    set(doc.dirty, is_dirty(doc));
    set(doc.caret, Doc_Caret.{ line, col });
}

// Select the bytes `start` to `end` of the document and show them.
select_range :: (doc: *Document, start: int, end: int) {
    move_caret(*doc.edit, start);
    move_caret(*doc.edit, end, true);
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
            set(ed.active, i);
            return doc;
        }
    }

    entered := enter_ui(ed);

    defer leave_ui(entered);

    doc := New(Document);

    ed.next_doc_id += 1;
    doc.id = ed.next_doc_id;
    doc.path = copy_string(full);
    doc.name = copy_string(file_name_of(full));

    doc.scope = create_scope();
    enter_scope(doc.scope);
    doc.version = create_signal(0);
    doc.dirty = create_signal(false);
    doc.caret = create_signal(Doc_Caret.{});
    doc.diagnostics_rev = create_signal(0);
    leave_scope();

    text, ok := read_entire_file(full);

    if ok {
        set_contents(*doc.edit, text);
        free(text.data);
    } else {
        set_status(ed, tprint("New file %", full));
    }

    doc.saved_version = doc.edit.buffer.version;
    sync_doc(doc);
    array_add(*ed.docs, doc);
    set(ed.active, ed.docs.count - 1);
    bump(ed.docs_rev);

    return doc;
}

// Write the active document to disk.
save_document :: (ed: *Editor) -> bool {
    doc := active_document(ed);
    if !doc return false;

    if !doc.path.count {
        set_status(ed, "Open a path with Cmd+O first");
        return false;
    }

    text := contents(*doc.edit);

    if !write_entire_file(doc.path, text) {
        set_status(ed, tprint("Could not save %", doc.path));
        return false;
    }

    doc.saved_version = doc.edit.buffer.version;
    sync_doc(doc);
    sync_language(ed);
    if doc.lsp_version >= 0 Lsp.send(*ed.language, "textDocument/didSave", tprint("{\"textDocument\":{\"uri\":%}}", Lsp.quote(Lsp.uri(doc.path))));

    set_status(ed, tprint("Saved %", doc.name));
    mark_tree_dirty(ed);

    return true;
}

// Close the active tab; a document with unsaved changes asks for a second request. The document is
// kept until the frame that takes its widgets down has run: see `reap_documents`.
close_active :: (ed: *Editor) {
    doc := active_document(ed);
    if !doc return;

    if is_dirty(doc) && !doc.close_armed {
        doc.close_armed = true;
        set_status(ed, tprint("% has unsaved changes: close again to discard them", doc.name));
        return;
    }

    if doc.lsp_version >= 0 {
        Lsp.cancel_document(*ed.language, Lsp.uri(doc.path));
        Lsp.send(*ed.language, "textDocument/didClose", tprint("{\"textDocument\":{\"uri\":%}}", Lsp.quote(Lsp.uri(doc.path))));
    }

    clear_language_popup(ed);

    index := get(ed.active);

    array_ordered_remove_by_index(*ed.docs, index);
    doc.retired_at = ed.ui.reactive.flush_id;
    array_add(*ed.retired, doc);

    set(ed.active, max(min(index, ed.docs.count - 1), 0));
    bump(ed.docs_rev);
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
        dispose(doc.scope);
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

// Replace the completion filter.
set_completion_filter :: (ed: *Editor, text: string) {
    set_contents(*ed.completion_filter, text);
    bump(ed.filter_rev);
}

// Declare the whole editor. It runs once.
build :: (ed: *Editor) {
    ed.ui.on_key = .{ global_keys, ed };

    ed.pane_key = create_memo(ed, (ed: *Editor) -> u64 {
        doc := active_document(ed);
        if !doc return 0;

        return doc.id * 2 + (ifx get(ed.line_numbers) then cast(u64) 1 else cast(u64) 0);
    });

    for column() {
        for pane: split(.HORIZONTAL, ed.sidebar, .{ min = 140 }) {
            if pane == 0 file_tree(ed);
            else editor_pane(ed);
        }

        show(ed, (ed: *Editor) -> bool {
            return get(ed.quick_open_open);
        }, quick_open_overlay);
    }
}

// Shortcuts that work wherever the focus is: Cmd or Ctrl with S, W, O, F, L, and the language keys.
// It sees keys before the focused widget and returns true for the ones it used.
global_keys :: (data: *void, ui: *UI_State, event: Input_Event) -> bool {
    ed := cast(*Editor) data;

    if event.kind != .KEY || event.repeat return false;

    if primary(event.mods) {
        if event.key == {
            case cast(Key_Code) #char "S";
                if event.mods.shift request_path(ed, ui, .SAVE);
                else save_document(ed);

                return true;
            case cast(Key_Code) #char "W";
                close_active(ed);
                return true;
            case cast(Key_Code) #char "O";
                request_path(ed, ui, ifx event.mods.shift then .FOLDER else .OPEN);
                return true;
            case cast(Key_Code) #char "F";
                if event.mods.shift format_document(ed);
                else set(ed.search_open, !peek(ed.search_open));

                return true;
            case cast(Key_Code) #char "L";
                set(ed.line_numbers, !peek(ed.line_numbers));
                return true;
        }
    }

    if event.key == .ESCAPE {
        set(ed.search_open, false);
        set(ed.quick_open_open, false);
        clear_language_popup(ed);
    }

    language_key(ed, event);

    return false;
}

// The path prompt that stands in for a native open dialog.
quick_open_overlay :: (ed: *Editor) {
    t := theme();

    for column(.{ padding = 60, align = .CENTER }) {
        for panel(.{ padding = 12, gap = 8, width = 520, radius = t.radius, border = 1, border_color = t.outline }) {
            label_with(ed, (ed: *Editor) -> string {
                kind := get(ed.prompt_kind);

                if kind == .SAVE return "Save as (absolute, or relative to the folder)";
                if kind == .FOLDER return "Open folder";

                return "Open file (absolute, or relative to the folder)";
            }, .{ muted = true });

            text_field(*ed.quick_open_path, .{ placeholder = "path/to/file.jai", on_submit = handler(ed, submit_prompt) });
        }
    }
}

submit_prompt :: (ed: *Editor) {
    path := contents(*ed.quick_open_path);
    if !path.count return;

    if use_selected_path(ed, peek(ed.prompt_kind), path) {
        set(ed.quick_open_open, false);
        set_contents(*ed.quick_open_path, "");
    }
}

// The file tree, one row per entry.
file_tree :: (ed: *Editor) {
    for panel(.{ grow = 1 }) {
        label_with(ed, (ed: *Editor) -> string {
            get(ed.root_rev);
            return file_name_of(ed.root);
        }, .{ muted = true, padding = 8 });

        for scroll(.{ grow = 1, padding = 4 }) {
            each(ed, tree_count, tree_key, tree_row);
        }
    }
}

// What a tree row needs after it was built. Its path is a copy: the tree is listed again freely.
Tree_Row :: struct {
    ed: *Editor;
    path: string;
    depth: int;
    is_directory: bool;
    selected: *Memo(bool);
    expanded: *Memo(bool);
}

tree_count :: (ed: *Editor) -> int {
    get(ed.tree_rev);
    if ed.tree_dirty rebuild_tree(ed);

    return ed.tree.count;
}

tree_key :: (ed: *Editor, index: int) -> u64 {
    entry := ed.tree[index];

    return hash_text(entry.path, ifx entry.is_directory then cast(u64) 7 else cast(u64) 3);
}

tree_row :: (ed: *Editor, item: *Each_Item) {
    entry := ed.tree[peek(item.index)];

    row := scoped_new(Tree_Row);
    row.ed = ed;
    row.path = copy_string(entry.path);
    row.depth = entry.depth;
    row.is_directory = entry.is_directory;
    on_cleanup(row, (row: *Tree_Row) {
        free(row.path.data);
    });

    // A memo tells its reader only when the answer changed, so one tab switch or one folder toggle
    // updates the rows it affects and no others.
    row.selected = create_memo(row, (row: *Tree_Row) -> bool {
        doc := active_document(row.ed);
        return doc != null && doc.path == row.path;
    });

    row.expanded = create_memo(row, (row: *Tree_Row) -> bool {
        get(row.ed.expanded_rev);
        return is_expanded(row.ed, row.path);
    });

    options := List_Item_Options.{ indent = row.depth * 14.0, on_click = handler(row, tree_click) };
    options.selected = source(row, (row: *Tree_Row) -> bool {
        return get(row.selected);
    });

    node := list_item("", options);

    bind_text(node, row, (row: *Tree_Row) -> string {
        prefix := ifx row.is_directory then (ifx get(row.expanded) then "v " else "> ") else "  ";
        return tprint("%%", prefix, file_name_of(row.path));
    });
}

tree_click :: (row: *Tree_Row) {
    if row.is_directory toggle_directory(row.ed, row.path);
    else open_document(row.ed, row.path);
}

// Tabs, the search bar, the text and the status line.
editor_pane :: (ed: *Editor) {
    for column(.{ grow = 1 }) {
        for tab_bar() {
            each(ed, tab_count, tab_key, tab_row);
        }

        pane_region(ed);

        status_line(ed);
    }
}

// What a tab needs: its document by id, which stays right when the list changes.
Tab_Data :: struct {
    ed: *Editor;
    id: u64;
}

tab_count :: (ed: *Editor) -> int {
    get(ed.docs_rev);
    return ed.docs.count;
}

// A tab is rebuilt when its document is renamed: the caption is made once.
tab_key :: (ed: *Editor, index: int) -> u64 {
    doc := ed.docs[index];

    return hash_text(doc.name, doc.id);
}

tab_row :: (ed: *Editor, item: *Each_Item) {
    doc := ed.docs[peek(item.index)];

    data := scoped_new(Tab_Data);
    data.ed = ed;
    data.id = doc.id;

    options := Tab_Options.{ closable = true, on_select = handler(data, tab_select), on_close = handler(data, tab_close) };

    options.active = source(data, (data: *Tab_Data) -> bool {
        doc := find_document(data.ed, data.id);
        return doc != null && doc == active_document(data.ed);
    });

    options.dirty = source(data, (data: *Tab_Data) -> bool {
        doc := find_document(data.ed, data.id);
        return doc != null && get(doc.dirty);
    });

    tab(doc.name, options);
}

tab_select :: (data: *Tab_Data) {
    for data.ed.docs if it.id == data.id set(data.ed.active, it_index);
}

tab_close :: (data: *Tab_Data) {
    for data.ed.docs {
        if it.id == data.id {
            set(data.ed.active, it_index);
            close_active(data.ed);
            return;
        }
    }
}

// The part of the editor that follows the active document. It is built again when the document
// changes or the line numbers are switched, and not otherwise; everything in it that changes more
// often is a binding.
Pane_Region :: struct {
    ed: *Editor;
    fragment: *Node;
}

pane_region :: (ed: *Editor) {
    region := scoped_new(Pane_Region);
    region.ed = ed;
    region.fragment = widget(.FRAGMENT, .GROUP, .{});

    create_effect(region, (region: *Pane_Region) {
        get(region.ed.pane_key);

        // The effect owns what it builds, and builds without depending on what the widgets read.
        ui := context.ui;
        outer := context.reactive.current;

        context.reactive.current = null;
        array_add(*ui.stack, region.fragment);
        build_pane(region.ed);
        pop(*ui.stack);
        context.reactive.current = outer;
    });
}

// What the widgets in the pane of one document share.
Pane :: struct {
    ed: *Editor;
    doc: *Document;
}

build_pane :: (ed: *Editor) {
    doc := active_document(ed);

    if !doc {
        for column(.{ grow = 1, align = .CENTER, justify = .CENTER, gap = 6 }) {
            label("No file open", .{ size = 18 });
            label("Pick one in the tree or press Cmd+O (Ctrl+O)", .{ muted = true });
        }

        return;
    }

    pane := scoped_new(Pane);
    pane.ed = ed;
    pane.doc = doc;

    if ed.hover_doc != doc || ed.completion_doc != doc clear_language_popup(ed);

    show(pane, (pane: *Pane) -> bool {
        return get(pane.ed.search_open);
    }, (pane: *Pane) {
        search_bar(pane.ed);
    });

    options := Editor_Options.{ line_numbers = peek(ed.line_numbers), size = ed.config.font_size, highlight = highlight_jai, tab_width = ed.config.tab_width };
    node := text_editor(*doc.edit, options);

    // The widget reports nothing about the caret, so look after each event it handles.
    watch := scoped_new(Input_Watch);
    watch.inner = node.on_input;
    watch.doc = doc;
    node.on_input = .{ watched_input, watch };

    create_effect(pane, pane_marks);
    create_effect(pane, popup_guard);

    language_panel(pane);
}

Input_Watch :: struct {
    inner: Input_Handler;
    doc: *Document;
}

watched_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    watch := cast(*Input_Watch) data;

    watch.inner.proc(watch.inner.data, ui, node, event);
    sync_doc(watch.doc);
}

// The marks over the text: search matches and diagnostics. It finds the matches again when the
// text, the query or the mode changes.
pane_marks :: (pane: *Pane) {
    ed := pane.ed;
    doc := pane.doc;

    get(doc.version);
    get(doc.diagnostics_rev);
    get(ed.query_rev);
    get(ed.search_regex);

    if get(ed.search_open) {
        update_search(ed, doc);
    } else {
        array_reset(*ed.search_marks);
        ed.search_current = -1;
    }

    marks: [..] Text_Mark;
    marks.allocator = temp;
    for ed.search_marks array_add(*marks, it);
    for doc.diagnostic_marks array_add(*marks, it);

    set_marks(*doc.edit, marks);
    bump(ed.search_rev);
}

// A hover or completion list belongs to one text and caret; drop it when they change.
popup_guard :: (pane: *Pane) {
    ed := pane.ed;
    doc := pane.doc;

    get(doc.version);
    get(doc.caret);

    if ed.hover_doc && (ed.hover_doc != doc || ed.hover_version != doc.edit.buffer.version || ed.hover_cursor != doc.edit.cursor) clear_language_popup(ed);
}

// A row of the theme's surface colour.
surface_row :: (style: Node_Style) -> Widget_Container {
    bar := row(style);

    bind(bar.node, bar.node, (node: *Node, bound: *Node) {
        s := node.style;
        s.background = theme().surface;
        set_style(node, s);
    });

    return bar;
}

// The search bar: a query field, regex toggle and next/previous.
search_bar :: (ed: *Editor) {
    for surface_row(.{ padding = 6, gap = 8, align = .CENTER }) {
        label("Find", .{ muted = true });
        text_field(*ed.search_query, .{ placeholder = "text or regex", on_change = handler(ed, (ed: *Editor) {
            bump(ed.query_rev);
        }), on_submit = handler(ed, search_next) });

        checkbox(ed.search_regex, "Regex");

        button("Prev", .{ on_click = handler(ed, search_previous) });
        button("Next", .{ on_click = handler(ed, search_next) });

        summary := label_with(ed, (ed: *Editor) -> string {
            get(ed.search_rev);

            if ed.search_error.count return ed.search_error;

            return tprint("% matches", ed.search_marks.count);
        }, .{ muted = true });

        bind(summary, ed, (ed: *Editor, node: *Node) {
            get(ed.search_rev);

            style := node.text_style;
            style.color = ifx ed.search_error.count then theme().error else theme().text_muted;
            set_text_style(node, style);
        });
    }
}

search_next :: (ed: *Editor) {
    doc := active_document(ed);
    if doc step_match(ed, doc, 1);
}

search_previous :: (ed: *Editor) {
    doc := active_document(ed);
    if doc step_match(ed, doc, -1);
}

// The line below the text: path, caret position and the last message.
status_line :: (ed: *Editor) {
    for surface_row(.{ padding_x = 10, padding_y = 4, gap = 16 }) {
        show(ed, (ed: *Editor) -> bool {
            return active_document(ed) != null;
        }, (ed: *Editor) {
            label_with(ed, (ed: *Editor) -> string {
                doc := active_document(ed);
                if !doc return "";

                return ifx doc.path.count then doc.path else "(untitled)";
            }, .{ muted = true });

            label_with(ed, (ed: *Editor) -> string {
                doc := active_document(ed);
                if !doc return "";

                caret := get(doc.caret);
                return tprint("Ln %, Col %", caret.line + 1, caret.column + 1);
            }, .{ muted = true });

            show(ed, (ed: *Editor) -> bool {
                doc := active_document(ed);
                return doc != null && get(doc.dirty);
            }, (ed: *Editor) {
                label("modified", .{ color = theme().warning });
            });
        });

        spacer();
        label_with(ed, (ed: *Editor) -> string {
            return get(ed.status);
        }, .{ muted = true });
    }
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

    start, end := selection_range(*doc.edit);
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

// Free what a document owns. Its signals are not touched: they die with the UI, or with `dispose`
// of its scope.
release_document :: (doc: *Document) {
    free(doc.lsp_text);
    free_json(*doc.diagnostics);
    array_free(doc.diagnostic_marks);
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
        entry.path = copy_string(entry.path);
        entry.name = copy_string(entry.name);
        entry.depth = depth;
        array_add(*ed.tree, entry);

        if entry.is_directory && is_expanded(ed, entry.path) list_directory(ed, entry.path, depth + 1);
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

        if text != contents(*it.edit) {
            cursor := it.edit.cursor;

            set_contents(*it.edit, text);
            move_caret(*it.edit, min(cursor, it.edit.buffer.length));
            it.saved_version = it.edit.buffer.version;
            sync_doc(it);
        }
    }
}

// Which of the watcher and the language server need polling, and how soon.
plan_poll :: (ed: *Editor) {
    ed.next_poll = 0;

    if ed.watching ed.next_poll = ed.watch_wait;
    if ed.language.running ed.next_poll = LANGUAGE_POLL_SECONDS;
}

// There is no operating-system wakeup for the watcher or the pipes of the language server, so a
// timer asks them. It runs again only while one of them is there to ask.
poll_tick :: (ed: *Editor) {
    reap_documents(ed);
    poll_language(ed);

    if ed.watching {
        changed, needs_wait, wait_seconds := process_changes(*ed.watcher);
        if changed mark_tree_dirty(ed);

        ed.watch_wait = ifx needs_wait then max(wait_seconds, 0.05) else WATCH_POLL_SECONDS;
    }

    plan_poll(ed);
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
