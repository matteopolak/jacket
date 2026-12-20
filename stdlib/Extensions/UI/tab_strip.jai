// A strip of document tabs: a name and an icon each, a close button, a dot while the document has unsaved changes, and a
// right-click menu hook. The program owns the documents; the strip says which tab was picked, closed or right-clicked.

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
}

// Show the tabs of the open documents in a tab bar.
//
// - model: the tabs and what to do with them. `count` and `item` are required.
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

    bar := tab_bar();

    each(state, (state: *Tab_Strip_State) -> int {
        return state.model.count(state.model.data);
    }, (state: *Tab_Strip_State, index: int) -> u64 {
        item := state.model.item(state.model.data, index);

        return item.key * 31 + item.revision;
    }, tab_strip_tab);

    end_container(context.ui);

    return bar.node;
}

#scope_module

Tab_Strip_State :: struct {
    model: Tab_Strip_Model;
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

    options := Tab_Options.{ closable = true, icon = item.icon, on_select = handler(data, (data: *Strip_Tab) {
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
}

strip_tab_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    tab := cast(*Strip_Tab) data;
    context_proc := tab.state.model.context;

    if event.kind == .MOUSE_DOWN && event.button == .RIGHT && context_proc context_proc(tab.state.model.data, tab.key);
}
