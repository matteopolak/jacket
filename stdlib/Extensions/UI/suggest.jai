// The suggestion list: the popup a code editor shows while you type. Each row has a coloured icon for the kind of thing, its
// name with the letters you typed in the accent colour, and its type or signature muted at the right. Typing goes on in the
// text beneath: the program narrows the list with `suggest_query` as the word changes. Up, Down, Page Up and Page Down move the
// highlight, Enter or Tab or a click accepts, and Escape closes. A panel beside the list, built by a callback, describes the
// highlighted item; Ctrl or Cmd with Space shows and hides it.

// What a suggestion is. The numbers are the ones of the language server protocol's completion item kinds, so a kind from a
// server is `cast(Suggest_Kind) number`; a number outside 1 to 25 is `.OTHER`.
//
// ```jai
// assert(cast(Suggest_Kind) 3 == .FUNCTION);
// assert(cast(Suggest_Kind) 22 == .STRUCT);
// ```
Suggest_Kind :: enum u8 {
    OTHER;
    TEXT;
    METHOD;
    FUNCTION;
    CONSTRUCTOR;
    FIELD;
    VARIABLE;
    CLASS;
    INTERFACE;
    MODULE;
    PROPERTY;
    UNIT;
    VALUE;
    ENUM;
    KEYWORD;
    SNIPPET;
    COLOR;
    FILE;
    REFERENCE;
    FOLDER;
    ENUM_MEMBER;
    CONSTANT;
    STRUCT;
    EVENT;
    OPERATOR;
    TYPE_PARAMETER;
}

// The icon for a kind of suggestion: a cube for procedures, brackets for variables, a framed box for structs, a bulleted list
// for enums, a key for keywords and so on.
//
// ```jai
// assert(suggest_icon(.FUNCTION) == suggest_icon(.METHOD));
// assert(suggest_icon(.STRUCT) != suggest_icon(.ENUM));
// assert(suggest_icon(.FOLDER) == .FOLDER);
// ```
suggest_icon :: (kind: Suggest_Kind) -> Icon {
    if #complete kind == {
        case .OTHER; return .MORE_HORIZONTAL;
        case .TEXT; return .TEXT_UI;
        case .METHOD; #through;
        case .FUNCTION; #through;
        case .CONSTRUCTOR; return .CUBE;
        case .FIELD; #through;
        case .PROPERTY; return .SYMBOL_FIELD;
        case .VARIABLE; return .SYMBOL_VARIABLE;
        case .CLASS; #through;
        case .STRUCT; return .SYMBOL_STRUCT;
        case .INTERFACE; return .SYMBOL_INTERFACE;
        case .MODULE; return .SCRIPT;
        case .UNIT; return .GRID;
        case .VALUE; #through;
        case .CONSTANT; return .SYMBOL_CONSTANT;
        case .ENUM; return .SYMBOL_ENUM;
        case .KEYWORD; return .SYMBOL_KEYWORD;
        case .SNIPPET; return .SYMBOL_SNIPPET;
        case .COLOR; return .MATERIAL;
        case .FILE; return .FILE;
        case .REFERENCE; return .LINK;
        case .FOLDER; return .FOLDER;
        case .ENUM_MEMBER; return .SYMBOL_ENUM_MEMBER;
        case .EVENT; return .SYMBOL_EVENT;
        case .OPERATOR; return .SYMBOL_OPERATOR;
        case .TYPE_PARAMETER; return .TEXT_UI;
    }
}

// The colour of the icon for a kind of suggestion, from the current theme's code colours: procedures in the function colour,
// types in the type colour, fields in the property colour, constants, keywords and the rest each in theirs.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// assert(suggest_color(.FUNCTION) == theme().syntax_function);
// assert(suggest_color(.METHOD) == suggest_color(.FUNCTION));
// assert(suggest_color(.KEYWORD) == theme().syntax_keyword);
// pop_ui();
// ```
suggest_color :: (kind: Suggest_Kind) -> Color {
    t := theme();

    if #complete kind == {
        case .OTHER; #through;
        case .TEXT; #through;
        case .UNIT; return t.text_muted;
        case .METHOD; #through;
        case .FUNCTION; #through;
        case .CONSTRUCTOR; return t.syntax_function;
        case .FIELD; #through;
        case .PROPERTY; return t.syntax_property;
        case .VARIABLE; return t.info;
        case .CLASS; #through;
        case .INTERFACE; #through;
        case .ENUM; #through;
        case .STRUCT; return t.syntax_type;
        case .MODULE; return t.syntax_namespace;
        case .VALUE; return t.syntax_number;
        case .KEYWORD; return t.syntax_keyword;
        case .SNIPPET; return t.syntax_string;
        case .COLOR; return t.syntax_directive;
        case .FILE; return file_tint("a.txt");
        case .REFERENCE; return t.syntax_variable;
        case .FOLDER; return icon_tint(.FOLDER);
        case .ENUM_MEMBER; return t.syntax_enum_member;
        case .CONSTANT; return t.syntax_constant;
        case .EVENT; return t.warning;
        case .OPERATOR; return t.syntax_operator;
        case .TYPE_PARAMETER; return t.syntax_type_parameter;
    }
}

// One suggestion. The strings are copied into the list.
//
// ```jai
// item := Suggest_Item.{ label = "find_index", detail = "(text: string) -> int", kind = .FUNCTION, id = 4 };
// assert(item.sort_text == "" && item.filter_text == "");
// ```
Suggest_Item :: struct {
    label: string; // what it is called, drawn in the code font
    detail: string; // its type or signature, drawn muted at the right
    kind: Suggest_Kind;
    filter_text: string; // what the typed word is matched against; empty is the label
    sort_text: string; // the order of the list when every item has one; otherwise the order given
    id: int; // names the item to the callbacks
}

// What a suggestion callback runs: `proc(data, id)` with the id of an item. Make one with `suggest_pick`.
//
// ```jai
// pick: Suggest_Pick;
// assert(pick.proc == null);
// ```
Suggest_Pick :: struct {
    proc: (data: *void, id: int);
    data: *void;
}

// A `Suggest_Pick` that calls `proc(data, id)`.
//
// - data: passed to `proc`. It must outlive the list.
// - proc: what to run.
//
// ```jai
// chosen := 0;
// pick := suggest_pick(*chosen, (n: *int, id: int) {
//     n.* = id;
// });
// pick.proc(pick.data, 9);
// assert(chosen == 9);
// ```
suggest_pick :: (data: *$D, proc: (*D, int)) -> Suggest_Pick {
    return .{ cast((data: *void, id: int)) proc, data };
}

// What builds the side panel for an item: `proc(data, id, width)` declares the widgets, as a popup's build procedure does, in a
// column `width` points wide. Make one with `suggest_docs`.
//
// ```jai
// docs: Suggest_Docs;
// assert(docs.proc == null);
// ```
Suggest_Docs :: struct {
    proc: (data: *void, id: int, width: float);
    data: *void;
}

// A `Suggest_Docs` that calls `proc(data, id, width)`.
//
// - data: passed to `proc`. It must outlive the list.
// - proc: declares the panel's widgets for the item with this id.
//
// ```jai
// ui: UI_State;
// docs := suggest_docs(*ui, (u: *UI_State, id: int, width: float) {
//     label(tprint("item %", id), .{ wrap_width = width });
// });
// assert(docs.proc != null);
// ```
suggest_docs :: (data: *$D, proc: (*D, int, float)) -> Suggest_Docs {
    return .{ cast((data: *void, id: int, width: float)) proc, data };
}

// Options for `suggest_list`.
//
// ```jai
// options := Suggest_Options.{ lines = 6, query = "ab" };
// assert(options.docs_open && options.lines == 6);
// ```
Suggest_Options :: struct {
    query: string; // the word typed so far; the list shows the items it matches
    lines: int = 10; // how many rows show at once; the list scrolls past them
    width: float; // of the list in points; 0 is four fifths of the theme's `popup_width`
    docs: Suggest_Docs; // builds the panel beside the list; with none there is no panel
    docs_open: bool = true; // whether the panel shows at first
    docs_width: float; // of the panel; 0 is the theme's `popup_width`
    on_accept: Suggest_Pick; // runs with the id of the item Enter, Tab or a click chose, before the list closes
    on_select: Suggest_Pick; // runs with the id of the item that becomes the highlighted one
    on_close: Handler; // runs once when the list closes, whichever way
}

// Open a suggestion list against `anchor`, below it or above when there is no room under it. It does not take the keyboard
// focus: keys it does not use, such as letters, go on to the focused widget, and a click on a row leaves the focus where it was.
//
// - ui: the UI to open it in.
// - anchor: the rectangle it hangs from: the word being typed. The text of the rows lines up with the anchor's left edge.
// - items: the suggestions, in the order the server gave. With a `sort_text` on every one they are ordered by it, keeping the
//   given order among equals.
// - options: the typed word, the rows shown, the panel and the callbacks.
//
// Returns a handle: `suggest_query`, `suggest_move` and the rest act on it.
//
// ```jai
// ui := headless(.{ width = 900, height = 600 });
// defer free(*ui);
// frame(*ui);
// items: [3] Suggest_Item = .[
//     .{ label = "find_index", detail = "(text: string) -> int", kind = .FUNCTION, id = 10 },
//     .{ label = "found", detail = "bool", kind = .VARIABLE, id = 11 },
//     .{ label = "Found_Kind", kind = .ENUM, id = 12 },
// ];
// chosen := 0;
// list := suggest_list(*ui, .{ 200, 100, 0, 20 }, items, .{ on_accept = suggest_pick(*chosen, (n: *int, id: int) {
//     n.* = id;
// }) });
// frame(*ui);
// assert(is_open(list) && find_label(*ui, "found") != null);
// assert(suggest_query(list, "fid") == 2);
// send_key(*ui, .ARROW_DOWN);
// send_key(*ui, .ENTER);
// frame(*ui);
// assert(chosen == 12 && !is_open(list));
// ```
suggest_list :: (ui: *UI_State, anchor: UI_Rect, items: [] Suggest_Item, options: Suggest_Options = .{}) -> Popup {
    request: Suggest_Request;
    request.items = items;
    request.options = options;
    request.anchor = anchor;

    popup_options: Popup_Options;
    popup_options.placement = .BELOW;
    popup_options.keeps_focus = true;
    popup_options.click_through = true;
    popup_options.on_close = options.on_close;
    popup_options.style = .{ padding = SUGGEST_PADDING };

    overlay := open_overlay(ui, anchor, .POPUP, .POPUP, popup_options, *request, build_suggest);

    return .{ ui, overlay.id };
}

// Narrow the list to the items `query` matches: its letters in order in the item's `filter_text`, or the label, ignoring case.
// The order does not change, and the highlight goes to the first row. Returns how many rows match; a closed list gives 0.
//
// ```jai
// ui := headless(.{ width = 900, height = 600 });
// defer free(*ui);
// frame(*ui);
// items: [2] Suggest_Item = .[.{ label = "alpha", id = 1 }, .{ label = "beta", filter_text = "b_eta", id = 2 }];
// list := suggest_list(*ui, .{ 10, 10, 0, 20 }, items);
// frame(*ui);
// assert(suggest_query(list, "") == 2);
// assert(suggest_query(list, "al") == 1);
// assert(suggest_query(list, "b_e") == 1);
// assert(suggest_query(list, "zz") == 0);
// ```
suggest_query :: (popup: Popup, query: string) -> int {
    state := suggest_state(popup);

    if !state return 0;

    if query != state.query {
        free(state.query.data);
        state.query = copy_string(query);
        refilter(state, -1);
    }

    return state.shown.count;
}

// Replace the items, as when a server sends a fuller list for what was typed. The query stays, and the highlight stays on the
// item with the same id if it is still listed. Returns how many rows match.
//
// ```jai
// ui := headless(.{ width = 900, height = 600 });
// defer free(*ui);
// frame(*ui);
// first: [1] Suggest_Item = .[.{ label = "abc", id = 1 }];
// list := suggest_list(*ui, .{ 10, 10, 0, 20 }, first, .{ query = "a" });
// frame(*ui);
// second: [2] Suggest_Item = .[.{ label = "abc", id = 1 }, .{ label = "abd", id = 2 }];
// assert(suggest_replace(list, second) == 2);
// ```
suggest_replace :: (popup: Popup, items: [] Suggest_Item) -> int {
    state := suggest_state(popup);

    if !state return 0;

    keep := -1;
    chosen := selected_item(state);

    if chosen keep = chosen.id;

    free_suggest_items(state.items);
    array_reset(*state.items);

    for items array_add(*state.items, copy_suggest_item(it));

    state.generation += 1;
    sort_items(state);
    refilter(state, keep);

    return state.shown.count;
}

// Move the highlight by `rows`: negative goes up. The highlight stops at the ends, and wraps only when `wrap` is set.
//
// ```jai
// ui := headless(.{ width = 900, height = 600 });
// defer free(*ui);
// frame(*ui);
// items: [3] Suggest_Item = .[.{ label = "a", id = 1 }, .{ label = "b", id = 2 }, .{ label = "c", id = 3 }];
// list := suggest_list(*ui, .{ 10, 10, 0, 20 }, items);
// frame(*ui);
// suggest_move(list, 2);
// assert(suggest_selected(list) == 3);
// suggest_move(list, 1, true);
// assert(suggest_selected(list) == 1);
// ```
suggest_move :: (popup: Popup, rows: int, wrap := false) {
    state := suggest_state(popup);

    if !state || !state.shown.count return;

    at := peek(state.selected) + rows;

    if wrap at = (at % state.shown.count + state.shown.count) % state.shown.count;
    else at = clamp(at, 0, state.shown.count - 1);

    select_position(state, at);
}

// The id of the highlighted item, or -1 when nothing is listed or the list is closed.
//
// ```jai
// ui := headless(.{ width = 900, height = 600 });
// defer free(*ui);
// frame(*ui);
// items: [1] Suggest_Item = .[.{ label = "only", id = 5 }];
// list := suggest_list(*ui, .{ 10, 10, 0, 20 }, items);
// assert(suggest_selected(list) == 5);
// close_popup(list);
// frame(*ui);
// assert(suggest_selected(list) == -1);
// ```
suggest_selected :: (popup: Popup) -> int {
    state := suggest_state(popup);

    if !state return -1;

    item := selected_item(state);

    return ifx item then item.id else -1;
}

// Show the side panel if it is hidden and hide it if it shows. A list made with no `docs` has no panel and ignores this. Ctrl or
// Cmd with Space does the same from the keyboard.
//
// ```jai
// ui := headless(.{ width = 1200, height = 600 });
// defer free(*ui);
// frame(*ui);
// items: [1] Suggest_Item = .[.{ label = "only", id = 5 }];
// list := suggest_list(*ui, .{ 10, 10, 0, 20 }, items, .{ docs = suggest_docs(*ui, (u: *UI_State, id: int, width: float) {
//     label("notes");
// }) });
// frame(*ui);
// assert(find_label(*ui, "notes") != null);
// suggest_toggle_docs(list);
// frame(*ui);
// assert(find_label(*ui, "notes") == null);
// ```
suggest_toggle_docs :: (popup: Popup) {
    state := suggest_state(popup);

    if !state || !state.options.docs.proc return;

    set_docs_open(state, !peek(state.docs_open));
}

// Build the side panel again: its content changed, as when a server answered with the item's documentation.
//
// ```jai
// ui := headless(.{ width = 1200, height = 600 });
// defer free(*ui);
// frame(*ui);
// items: [1] Suggest_Item = .[.{ label = "only", id = 5 }];
// built := 0;
// list := suggest_list(*ui, .{ 10, 10, 0, 20 }, items, .{ docs = suggest_docs(*built, (n: *int, id: int, width: float) {
//     n.* += 1;
// }) });
// frame(*ui);
// suggest_refresh_docs(list);
// frame(*ui);
// assert(built == 2);
// ```
suggest_refresh_docs :: (popup: Popup) {
    state := suggest_state(popup);

    if state set(state.docs_rev, peek(state.docs_rev) + 1);
}

// How many rows match the typed word now.
//
// ```jai
// ui := headless(.{ width = 900, height = 600 });
// defer free(*ui);
// frame(*ui);
// items: [2] Suggest_Item = .[.{ label = "one", id = 1 }, .{ label = "two", id = 2 }];
// list := suggest_list(*ui, .{ 10, 10, 0, 20 }, items, .{ query = "t" });
// assert(suggest_shown(list) == 1);
// ```
suggest_shown :: (popup: Popup) -> int {
    state := suggest_state(popup);

    return ifx state then state.shown.count else 0;
}

#scope_file

SUGGEST_PADDING :: 4.0; // inside the popup, around the rows
SUGGEST_ROW_PADDING :: 6.0; // beside a row's icon and text
SUGGEST_ICON_SIZE :: 14.0;
SUGGEST_GAP :: 8.0; // between a row's icon and text
SUGGEST_DOCS_ROWS :: 5; // the least height of the side panel, in rows
SUGGEST_DETAIL_GAP :: 12.0; // between a row's name and its detail

// Where the side panel goes.
Suggest_Side :: enum u8 {
    RIGHT;
    LEFT;
    BELOW;
}

Suggest_Request :: struct {
    items: [] Suggest_Item;
    options: Suggest_Options;
    anchor: UI_Rect;
}

Suggest_State :: struct {
    ui: *UI_State;
    overlay: u64;
    items: [..] Suggest_Item;
    sorted: [..] int; // indexes into `items`, in the order they list
    shown: [..] int; // the ones the query matches, in that order
    query: string;
    options: Suggest_Options;
    side: Suggest_Side;
    word_x: float; // where the rows' text starts, which is the word being typed
    list_width: float;
    docs_width: float;
    generation: int; // changes with the items, so a row built for other items is made again
    list: *Node;
    selected: *Signal(int); // a position in `shown`
    revision: *Signal(int); // the shown rows changed
    docs_open: *Signal(bool);
    docs_rev: *Signal(int); // the side panel is built again
}

Suggest_Row :: struct {
    state: *Suggest_State;
    item: int; // an index into `items`
    generation: int;
    position: *Signal(int); // where the row is in the list now
}

copy_suggest_item :: (item: Suggest_Item) -> Suggest_Item {
    copy := item;

    copy.label = copy_string(item.label);
    copy.detail = copy_string(item.detail);
    copy.filter_text = copy_string(item.filter_text);
    copy.sort_text = copy_string(item.sort_text);

    return copy;
}

free_suggest_items :: (items: [] Suggest_Item) {
    for items {
        free(it.label.data);
        free(it.detail.data);
        free(it.filter_text.data);
        free(it.sort_text.data);
    }
}

suggest_state :: (popup: Popup) -> *Suggest_State {
    if !popup.ui return null;

    overlay := find_overlay(popup.ui, popup.id);

    if !overlay || overlay.closing || overlay.keys.proc != suggest_key return null;

    return cast(*Suggest_State) overlay.keys.data;
}

suggest_row_height :: () -> float {
    t := theme();

    return round_half_up(t.font_size * 1.3) + 2 * t.item_padding;
}

// How far the rows' text is from the popup's left edge.
suggest_text_offset :: () -> float {
    return SUGGEST_PADDING + SUGGEST_ROW_PADDING + SUGGEST_ICON_SIZE + SUGGEST_GAP;
}

selected_item :: (state: *Suggest_State) -> *Suggest_Item {
    at := peek(state.selected);

    if at < 0 || at >= state.shown.count return null;

    return *state.items[state.shown[at]];
}

// -1 if `a` sorts before `b`, 1 if after.
compare_text :: (a: string, b: string) -> int {
    shared := min(a.count, b.count);

    for 0..shared {
        if it == shared break;

        if a[it] != b[it] return ifx a[it] < b[it] then -1 else 1;
    }

    if a.count == b.count return 0;

    return ifx a.count < b.count then -1 else 1;
}

// Orders `sorted` by `sort_text` when every item has one, keeping the given order among equals; otherwise as given.
sort_items :: (state: *Suggest_State) {
    array_reset(*state.sorted);

    keyed := true;

    for state.items {
        array_add(*state.sorted, it_index);
        if !it.sort_text.count keyed = false;
    }

    if !keyed || state.sorted.count < 2 return;

    // A merge sort, which keeps equal keys in order.
    from := state.sorted;
    scratch := NewArray(from.count, int,, temp);
    width := 1;

    while width < from.count {
        start := 0;

        while start < from.count {
            middle := min(start + width, from.count);
            end := min(start + 2 * width, from.count);
            left := start;
            right := middle;

            for start..end - 1 {
                if left < middle && (right >= end || compare_text(state.items[from[left]].sort_text, state.items[from[right]].sort_text) <= 0) {
                    scratch[it] = from[left];
                    left += 1;
                } else {
                    scratch[it] = from[right];
                    right += 1;
                }
            }

            start += 2 * width;
        }

        for from from[it_index] = scratch[it_index];

        width *= 2;
    }
}

// Lists the items the query matches. The highlight goes to the item with id `keep` if it is still there, else to the first.
refilter :: (state: *Suggest_State, keep: int) {
    array_reset(*state.shown);

    position := 0;

    for state.sorted {
        item := state.items[it];
        text := ifx item.filter_text.count then item.filter_text else item.label;

        if !palette_match(text, state.query) continue;

        if item.id == keep && keep >= 0 position = state.shown.count;

        array_add(*state.shown, it);
    }

    set(state.selected, position);
    set(state.revision, peek(state.revision) + 1);

    if state.list scroll_to_index(state.list, position);

    notify_select(state);
}

notify_select :: (state: *Suggest_State) {
    item := selected_item(state);
    pick := state.options.on_select;

    if item && pick.proc pick.proc(pick.data, item.id);
}

select_position :: (state: *Suggest_State, position: int) {
    if position == peek(state.selected) return;

    set(state.selected, position);

    if state.list scroll_to_index(state.list, position);

    notify_select(state);
}

accept_position :: (state: *Suggest_State, position: int) {
    if position < 0 || position >= state.shown.count return;

    id := state.items[state.shown[position]].id;
    pick := state.options.on_accept;

    if pick.proc pick.proc(pick.data, id);

    overlay := find_overlay(state.ui, state.overlay);

    if overlay close_overlay(overlay);
}

set_docs_open :: (state: *Suggest_State, open: bool) {
    set(state.docs_open, open);

    overlay := find_overlay(state.ui, state.overlay);

    if !overlay return;

    // With the panel on the left the list stays where it was by moving the whole popup over the panel's width.
    anchor := overlay.node.anchor;

    anchor.x = state.word_x - suggest_text_offset();

    if open && state.side == .LEFT anchor.x -= state.docs_width + 1;

    overlay.node.anchor = anchor;
    mark_arrange(overlay.node);
}

suggest_key :: (data: *void, overlay: *Overlay, event: Input_Event) -> bool {
    state := cast(*Suggest_State) data;

    if event.kind != .KEY return false;

    at := peek(state.selected);
    count := state.shown.count;

    if event.key == .ARROW_DOWN || event.key == .ARROW_UP {
        if !count return false;

        select_position(state, (at + ifx event.key == .ARROW_DOWN then 1 else count - 1) % count);

        return true;
    }

    if event.key == .PAGE_DOWN || event.key == .PAGE_UP {
        if !count return false;

        step := ifx event.key == .PAGE_DOWN then state.options.lines else -state.options.lines;

        select_position(state, clamp(at + step, 0, count - 1));

        return true;
    }

    if event.key == .ENTER || event.key == .TAB {
        if !count return false;

        accept_position(state, at);

        return true;
    }

    if event.key == .SPACEBAR && (event.mods.ctrl || event.mods.super) && state.options.docs.proc {
        set_docs_open(state, !peek(state.docs_open));

        return true;
    }

    return false;
}

build_suggest :: (data: *void, overlay: *Overlay) {
    request := cast(*Suggest_Request) data;
    options := request.options;
    t := theme();

    state := scoped_new(Suggest_State);
    state.ui = overlay.ui;
    state.overlay = overlay.id;
    state.query = copy_string(options.query);
    state.options = options;
    state.options.lines = max(options.lines, 1);
    state.selected = signal(0);
    state.revision = signal(0);
    state.docs_rev = signal(0);
    state.docs_open = signal(options.docs_open && options.docs.proc != null);
    state.word_x = request.anchor.x;
    state.list_width = ifx options.width > 0 then options.width else round_half_up(t.popup_width * 0.8);
    state.docs_width = ifx options.docs_width > 0 then options.docs_width else t.popup_width;
    overlay.keys = .{ suggest_key, state };

    for request.items array_add(*state.items, copy_suggest_item(it));

    on_cleanup(state, (state: *Suggest_State) {
        free_suggest_items(state.items);
        free(state.query.data);
        array_free(state.items);
        array_free(state.sorted);
        array_free(state.shown);
    });

    sort_items(state);
    refilter(state, -1);

    // The panel goes right of the list, or left of it when the window has no room, or under it when it has neither.
    anchor := request.anchor;
    room := overlay.ui.size.x;
    both := state.list_width + state.docs_width + 1 + 2 * SUGGEST_PADDING;

    if options.docs.proc {
        if anchor.x - suggest_text_offset() + both > room {
            if anchor.x - suggest_text_offset() - state.docs_width - 1 >= 0 && anchor.x - suggest_text_offset() + state.list_width + 2 * SUGGEST_PADDING <= room state.side = .LEFT;
            else state.side = .BELOW;
        }
    }

    if state.side == .BELOW state.docs_width = state.list_width - 2 * SUGGEST_PADDING;

    overlay.node.axis = ifx state.side == .BELOW then Layout_Axis.VERTICAL else Layout_Axis.HORIZONTAL;
    overlay.node.anchor.x = anchor.x - suggest_text_offset();

    if peek(state.docs_open) && state.side == .LEFT overlay.node.anchor.x -= state.docs_width + 1;

    show(state, (state: *Suggest_State) -> bool {
        return get(state.docs_open) && state.side == .LEFT;
    }, (state: *Suggest_State) {
        build_docs_panel(state);
        vertical_rule();
    });

    for column(.{}) {
        build_suggest_list(state);

        show(state, (state: *Suggest_State) -> bool {
            return get(state.docs_open) && state.side == .BELOW;
        }, (state: *Suggest_State) {
            horizontal_rule();
            build_docs_panel(state);
        });
    }

    show(state, (state: *Suggest_State) -> bool {
        return get(state.docs_open) && state.side == .RIGHT;
    }, (state: *Suggest_State) {
        vertical_rule();
        build_docs_panel(state);
    });
}

vertical_rule :: () {
    for column(.{ width = 1, background = theme().outline }) {}
}

horizontal_rule :: () {
    for column(.{ height = 1, background = theme().outline }) {}
}

build_suggest_list :: (state: *Suggest_State) {
    height := suggest_row_height();

    state.list = virtual_list(state, (state: *Suggest_State) -> int {
        get(state.revision);

        return state.shown.count;
    }, (state: *Suggest_State, index: int) -> u64 {
        return (cast(u64) state.generation << 32) | cast(u64) state.shown[index];
    }, suggest_row, .{ row_height = height, style = .{ width = state.list_width, height = height * min(max(state.shown.count, 1), state.options.lines) } });

    // The list is as tall as its rows, up to `lines` of them.
    bind(state.list, state, (state: *Suggest_State, list: *Node) {
        get(state.revision);

        style := list.style;

        style.height = suggest_row_height() * min(max(state.shown.count, 1), state.options.lines);
        set_style(list, style);
    });
}

suggest_row :: (state: *Suggest_State, item: *Each_Item) {
    t := theme();
    row := scoped_new(Suggest_Row);

    row.state = state;
    row.item = cast(int) (item.key & 0xFFFFFFFF);
    row.generation = cast(int) (item.key >> 32);
    row.position = item.index;

    entry := state.items[row.item];
    line := begin_container(.HORIZONTAL, .MENU_ITEM, .{ gap = SUGGEST_GAP, align = .CENTER, padding_x = SUGGEST_ROW_PADDING, height = suggest_row_height(), radius = t.radius_small });

    line.pointer = true;
    line.animated = true;
    line.on_click = handler(row, (row: *Suggest_Row) {
        if row.generation != row.state.generation return;

        for row.state.shown {
            if it == row.item {
                accept_position(row.state, it_index);
                return;
            }
        }
    });

    set_label(line, entry.label);

    bind(line, row, (row: *Suggest_Row, line: *Node) {
        style := line.style;
        chosen := get(row.state.selected) == get(row.position);

        style.background = ifx chosen then theme().accent_soft else with_alpha(theme().surface_hover, 0.9 * interaction_of(line).hover_t);
        set_style(line, style);
        set_value(line, ifx chosen then "selected" else "");
    });

    icon(suggest_icon(entry.kind), .{ size = SUGGEST_ICON_SIZE, color = suggest_color(entry.kind) });
    suggest_text(row);
    end_container(context.ui);
}

// The text of a row: the name in the code font with the letters the query matched in the accent colour, and the detail muted at
// the right, cut short to fit.
suggest_text :: (row: *Suggest_Row) -> *Node {
    node := widget(.LEAF, .CUSTOM, .{ grow = 1 });

    node.paint_data = row;
    node.measure = (ui: *UI_State, node: *Node) -> Vec2 {
        t := theme();

        return .{ 0, font_metrics(*ui.text, .MONO, t.mono_size).line_height };
    };

    node.paint = (ui: *UI_State, node: *Node) {
        row := cast(*Suggest_Row) node.paint_data;
        state := row.state;

        if row.generation != state.generation || row.item >= state.items.count return;

        item := state.items[row.item];
        t := theme();
        regular := Text_Style.{ font = .MONO, size = t.mono_size, color = t.text };
        hit := Text_Style.{ font = .MONO_SEMIBOLD, size = t.mono_size, color = t.accent };
        metrics := font_metrics(*ui.text, regular.font, regular.size);
        top := node.rect.y + (node.rect.h - metrics.line_height) / 2;

        // The query colours the name only when the name itself matches: a server may match on other text.
        query := ifx palette_match(item.label, state.query) then state.query else "";
        used := draw_matched_text(ui, node.rect.x, top, item.label, query, regular, hit);

        room := node.rect.w - used - SUGGEST_DETAIL_GAP;

        if item.detail.count && room > 24 {
            muted := Text_Style.{ size = t.caption_size, color = t.text_muted };
            shown := ellipsize(ui, item.detail, muted, room);

            draw_text_baseline(ui, node.rect.x + node.rect.w - shaped_width(*ui.text, shown, muted), top + metrics.ascent, shown, muted);
        }
    };

    bind(node, row, (row: *Suggest_Row, node: *Node) {
        get(row.state.revision);
        invalidate_paint(node);
    });

    return node;
}

// The side panel: what `docs` builds for the highlighted item, in a column that scrolls.
build_docs_panel :: (state: *Suggest_State) {
    style := Node_Style.{ width = state.docs_width, padding = 8 };
    panel := begin_container(.VERTICAL, .SCROLL, style);

    panel.scrolls = true;
    panel.pointer = true;
    make_scrollbars(panel);

    bind(panel, state, (state: *Suggest_State, panel: *Node) {
        get(state.revision);

        style := panel.style;
        rows := max(min(state.shown.count, state.options.lines), SUGGEST_DOCS_ROWS);

        style.height = suggest_row_height() * rows;
        set_style(panel, style);
    });

    each(state, (state: *Suggest_State) -> int {
        get(state.selected);
        get(state.docs_rev);
        get(state.revision);

        return ifx selected_item(state) then 1 else 0;
    }, (state: *Suggest_State, index: int) -> u64 {
        item := selected_item(state);

        return (cast(u64) get(state.docs_rev) << 48) | (cast(u64) state.generation << 32) | cast(u64) item.id;
    }, (state: *Suggest_State, item: *Each_Item) {
        chosen := selected_item(state);
        docs := state.options.docs;

        if chosen docs.proc(docs.data, chosen.id, state.docs_width - 16);
    });

    end_container(context.ui);
}
