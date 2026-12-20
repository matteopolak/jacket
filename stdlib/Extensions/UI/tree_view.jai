// A tree of rows, such as a file tree: icons, chevrons, indentation, selection, a click, a right click, and only the rows
// in view built. The program owns the tree and lists it; the widget draws it and says what was done to which row.

// One row of a tree.
//
// ```jai
// item := Tree_Item.{ key = 7, label = "src", depth = 1, icon = .FOLDER, expandable = true };
// assert(item.depth == 1);
// ```
Tree_Item :: struct {
    key: u64; // names the row across changes to the list (a hash of a path)
    label: string; // copied when the row is built
    description: string; // what kind of row it is ("folder"): with the label it names the row to tests and assistive technology
    depth: int;
    icon: Icon;
    open_icon: Icon; // the icon while the row is expanded (an open folder); none keeps `icon`
    icon_color: Color; // alpha 0 is the muted text colour
    expandable: bool; // shows a chevron; rows that cannot expand keep the room for one
}

// What `tree_view` asks of the program. Every procedure gets `data`. `count`, `selected` and `expanded` may read signals:
// the rows that read them are updated when they change.
//
// ```jai
// model := Tree_Model.{};
// assert(model.count == null);
// ```
Tree_Model :: struct {
    data: *void;
    count: (data: *void) -> int; // how many rows there are now
    item: (data: *void, index: int) -> Tree_Item; // row `index`, in temporary storage if it needs any
    selected: (data: *void, key: u64) -> bool; // whether the row is the selected one
    expanded: (data: *void, key: u64) -> bool; // whether the row's children are shown (the chevron points down)
    activate: (data: *void, key: u64, on_chevron: bool); // the row was clicked: `on_chevron` when the click was on its chevron
    context: (data: *void, key: u64); // the row was right-clicked
    decorate: (data: *void, key: u64, row: *Node); // each row, once built: add a drop target or a drag source
}

// Show a tree.
//
// - model: the rows and what to do with them. `count` and `item` are required; the other procedures may be null.
// - style: the list's own style; with no size it fills its parent.
//
// ```jai
// Tree :: struct {
//     rows: [3] string = .["src", "main.jai", "util.jai"];
//     opened: *Signal(int);
// }
//
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// tree: Tree;
// mount(*ui, *tree, (t: *Tree) {
//     t.opened = signal(0);
//
//     model := Tree_Model.{ data = t };
//     model.count = (data: *void) -> int {
//         return 3;
//     };
//     model.item = (data: *void, index: int) -> Tree_Item {
//         t := cast(*Tree) data;
//         return .{ key = cast(u64) index + 1, label = t.rows[index], depth = ifx index == 0 then 0 else 1, icon = file_icon(t.rows[index], index == 0), expandable = index == 0 };
//     };
//     model.activate = (data: *void, key: u64, on_chevron: bool) {
//         t := cast(*Tree) data;
//         set(t.opened, cast(int) key);
//     };
//
//     tree_view(model);
// });
// frame(*ui);
// click(*ui, find_label(*ui, "main.jai"));
// frame(*ui);
// assert(peek(tree.opened) == 2);
// ```
tree_view :: (model: Tree_Model, style: Node_Style = .{ grow = 1, padding = 4 }) -> *Node {
    state := scoped_new(Tree_State);
    state.model = model;

    return virtual_list(state, (state: *Tree_State) -> int {
        return state.model.count(state.model.data);
    }, (state: *Tree_State, index: int) -> u64 {
        return state.model.item(state.model.data, index).key;
    }, tree_row_build, .{ style = style });
}

#scope_module

Tree_State :: struct {
    model: Tree_Model;
}

// What a row needs after it was built. The label is a copy: the program lists its tree again freely.
Tree_Row :: struct {
    state: *Tree_State;
    key: u64;
    depth: int;
    expandable: bool;
    icon: Icon;
    open_icon: Icon;
    icon_color: Color;
    selected: *Memo(bool);
    expanded: *Memo(bool);
    label: string;
    node: *Node;
}

tree_row_build :: (state: *Tree_State, slot: *Each_Item) {
    model := state.model;
    item := model.item(model.data, peek(slot.index));

    row := scoped_new(Tree_Row);
    row.state = state;
    row.key = item.key;
    row.depth = item.depth;
    row.expandable = item.expandable;
    row.icon = item.icon;
    row.open_icon = item.open_icon;
    row.icon_color = item.icon_color;
    row.label = copy_string(item.label);
    on_cleanup(row, (row: *Tree_Row) {
        free(row.label.data);
    });

    // A memo tells its reader only when the answer changed, so one selection or one folder toggle updates the rows it
    // affects and no others.
    row.selected = memo(row, (row: *Tree_Row) -> bool {
        selected := row.state.model.selected;
        return selected != null && selected(row.state.model.data, row.key);
    });

    row.expanded = memo(row, (row: *Tree_Row) -> bool {
        expanded := row.state.model.expanded;
        return expanded != null && expanded(row.state.model.data, row.key);
    });

    options := List_Item_Options.{ indent = item.depth * 14.0, on_click = handler(row, tree_row_click), icon = item.icon, icon_color = item.icon_color, disclosure = ifx item.expandable then Disclosure.CLOSED else .LEAF };
    node := list_item(row.label, row.selected, options);

    row.node = node;
    set_label(node, ifx item.description.count then tprint("% %", item.description, item.label) else item.label);
    node.all_buttons = true;
    node.on_input = .{ tree_row_input, row };

    if item.expandable {
        bind(node, row, (row: *Tree_Row, node: *Node) {
            open := get(row.expanded);

            set_disclosure(node, ifx open then Disclosure.OPEN else .CLOSED);
            if row.open_icon != .NONE set_item_icon(node, ifx open then row.open_icon else row.icon, row.icon_color);
        });
    }

    decorate := model.decorate;

    if decorate decorate(model.data, item.key, node);
}

tree_row_click :: (row: *Tree_Row) {
    model := row.state.model;

    if !model.activate return;

    ui := current_ui();

    // The chevron is the first thing in the row: a click left of the icon is on it.
    edge := row.node.rect.x + theme().padding + row.depth * 14.0 + theme().icon_size + 2;

    model.activate(model.data, row.key, row.expandable && ui.input.mouse_x < edge);
}

tree_row_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    row := cast(*Tree_Row) data;
    context_proc := row.state.model.context;

    if event.kind == .MOUSE_DOWN && event.button == .RIGHT && context_proc context_proc(row.state.model.data, row.key);
}
