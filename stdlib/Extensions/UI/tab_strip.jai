// A strip of document tabs: a name and an icon each, a close button, a dot while the document has unsaved changes, a
// right-click menu hook, and tabs that can be dragged to reorder them or move them to another strip. The program owns the
// documents; the strip says which tab was picked, closed, right-clicked or dropped.

// One tab.
//
// ```jai
// item := Tab_Item.{ key = 3, label = "main.jai", icon = .SCRIPT };
// assert(item.label == "main.jai");
// ```
Tab_Item :: struct {
    key: u64; // names the document across changes to the list
    label: string; // copied when the tab is built
    icon: Icon;
    icon_color: Color; // alpha 0 follows the caption's colour
    revision: u64; // change it to build the tab again, such as when the document is renamed
}

// What `tab_strip` asks of the program. Every procedure gets `data`. `count`, `active` and `dirty` may read signals: the
// tabs that read them are updated when they change.
//
// ```jai
// model := Tab_Strip_Model.{};
// assert(model.count == null);
// ```
Tab_Strip_Model :: struct {
    data: *void;
    count: (data: *void) -> int;
    item: (data: *void, index: int) -> Tab_Item;
    active: (data: *void, key: u64) -> bool; // whether the document is the shown one
    dirty: (data: *void, key: u64) -> bool; // whether it has unsaved changes
    select: (data: *void, key: u64); // the tab was clicked
    close: (data: *void, key: u64); // its close button was clicked
    context: (data: *void, key: u64); // the tab was right-clicked

    // A tab was dropped on this strip. `from` is the `data` of the strip it came from, which is `data` when it was reordered
    // inside this one; `key` names the tab there; `before` is the key of the tab it goes in front of, 0 for the end. The
    // program moves the document. With no `drop`, the tabs cannot be dragged and the strip takes no drops.
    drop: (data: *void, from: *void, key: u64, before: u64);

    // With `floating`, nothing is painted behind the tabs, so a strip above a `panel` shows the window around it.
    floating: bool;
}

// Show the tabs of the open documents in a tab bar.
//
// - model: the tabs and what to do with them. `count` and `item` are required. Give `drop` to let the user drag a tab: a
//   line shows the place between two tabs it would take, or the whole strip is tinted for the end. Strips whose `drop` is
//   set take each other's tabs. For a program with several strips, `from` tells them apart.
//
// ```jai
// Docs :: struct {
//     names: [2] string = .["a.txt", "b.txt"];
//     shown: *Signal(int);
// }
//
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// docs: Docs;
// mount(*ui, *docs, (d: *Docs) {
//     d.shown = signal(1);
//
//     model := Tab_Strip_Model.{ data = d };
//     model.count = (data: *void) -> int {
//         return 2;
//     };
//     model.item = (data: *void, index: int) -> Tab_Item {
//         d := cast(*Docs) data;
//         return .{ key = cast(u64) index + 1, label = d.names[index] };
//     };
//     model.active = (data: *void, key: u64) -> bool {
//         d := cast(*Docs) data;
//         return get(d.shown) == cast(int) key;
//     };
//     model.select = (data: *void, key: u64) {
//         d := cast(*Docs) data;
//         set(d.shown, cast(int) key);
//     };
//
//     tab_strip(model);
// });
// frame(*ui);
// assert(find_label(*ui, "a.txt").value == "selected");
// click(*ui, find_label(*ui, "b.txt"));
// frame(*ui);
// assert(find_label(*ui, "b.txt").value == "selected");
// ```
tab_strip :: (model: Tab_Strip_Model) -> *Node {
    state := scoped_new(Tab_Strip_State);
    state.model = model;

    state.builds.allocator = context.allocator;

    on_cleanup(state, (state: *Tab_Strip_State) {
        deinit(*state.builds);
    });

    bar := make_tab_bar(.{}, model.floating);

    each(state, (state: *Tab_Strip_State) -> int {
        return state.model.count(state.model.data);
    }, (state: *Tab_Strip_State, index: int) -> u64 {
        return build_key(state, state.model.item(state.model.data, index));
    }, tab_strip_tab);

    end_container(context.ui);

    // Dropped on the empty part of the strip, a tab goes last.
    if model.drop {
        bar.node.pointer = true;

        drop_target(bar.node, TAB_DRAG_KIND, drop_handler(state, (state: *Tab_Strip_State, payload: *Drag_Payload, info: Drop_Info) {
            state.model.drop(state.model.data, payload.data, cast(u64) payload.id, 0);
        }));
    }

    return bar.node;
}

#scope_module

TAB_DRAG_KIND :: "tab";

Tab_Strip_State :: struct {
    model: Tab_Strip_Model;
    builds: Table(u64, Tab_Build); // by document key
    last_build: u64;
}

// The revision a document's tab was last built for, and the number that names that build.
Tab_Build :: struct {
    revision: u64;
    number: u64;
}

// The `each` key of a tab: a new number whenever the document's revision changes, so no two
// documents or revisions ever share one.
build_key :: (state: *Tab_Strip_State, item: Tab_Item) -> u64 {
    build := table_find_pointer(*state.builds, item.key);

    if build && build.revision == item.revision return build.number;

    state.last_build += 1;
    table_set(*state.builds, item.key, .{ item.revision, state.last_build });

    return state.last_build;
}

Strip_Tab :: struct {
    state: *Tab_Strip_State;
    key: u64;
}

tab_strip_tab :: (state: *Tab_Strip_State, slot: *Each_Item) {
    model := state.model;
    item := model.item(model.data, peek(slot.index));

    data := scoped_new(Strip_Tab);
    data.state = state;
    data.key = item.key;

    options := Tab_Options.{ closable = true, icon = item.icon, icon_color = item.icon_color, on_select = handler(data, (data: *Strip_Tab) {
        select := data.state.model.select;
        if select select(data.state.model.data, data.key);
    }), on_close = handler(data, (data: *Strip_Tab) {
        close := data.state.model.close;
        if close close(data.state.model.data, data.key);
    }) };

    active := memo(data, (data: *Strip_Tab) -> bool {
        active := data.state.model.active;
        return active != null && active(data.state.model.data, data.key);
    });

    dirty := memo(data, (data: *Strip_Tab) -> bool {
        dirty := data.state.model.dirty;
        return dirty != null && dirty(data.state.model.data, data.key);
    });

    node := tab(item.label, active, dirty, options);

    node.all_buttons = true;
    node.on_input = .{ strip_tab_input, data };

    if model.drop {
        drag_source(node, TAB_DRAG_KIND, item.label, id = cast(s64) item.key, data = model.data);
        drop_target(node, TAB_DRAG_KIND, drop_handler(data, strip_tab_drop), mark = .INSERTION);
    }
}

// A tab was dropped on this tab: in front of it when the pointer is in its left half, behind it otherwise.
strip_tab_drop :: (tab: *Strip_Tab, payload: *Drag_Payload, info: Drop_Info) {
    model := tab.state.model;

    if payload.data == model.data && cast(u64) payload.id == tab.key return;

    before := tab.key;

    if info.fx >= 0.5 {
        before = 0;

        for 0..model.count(model.data) - 1 {
            if model.item(model.data, it).key != tab.key continue;

            if it + 1 < model.count(model.data) before = model.item(model.data, it + 1).key;

            break;
        }

        // Behind the last tab is the end; behind a tab the dragged one is already in front of is where it is.
        if before == cast(u64) payload.id && payload.data == model.data return;
    }

    model.drop(model.data, payload.data, cast(u64) payload.id, before);
}

strip_tab_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    tab := cast(*Strip_Tab) data;
    context_proc := tab.state.model.context;

    if event.kind == .MOUSE_DOWN && event.button == .RIGHT && context_proc context_proc(tab.state.model.data, tab.key);
}
