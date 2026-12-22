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
    edit: *Text_Edit; // not null: the row is a name being typed, a field in place of the label (see `tree_view`)
    error: string; // an editing row: what is wrong with the name, under the field in the error colour; empty for none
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
    submit: (data: *void, key: u64); // Enter in an editing row's field
    cancel: (data: *void, key: u64); // Escape in an editing row's field, or the field lost focus
}

// Show a tree.
//
// - model: the rows and what to do with them. `count` and `item` are required; the other procedures may be null.
// - style: the list's own style; with no size it fills its parent.
//
// A row whose item has `edit` set is a name being typed in place, as when a file is created or renamed: the row's icon
// and a text field over that `Text_Edit`, focused when the row is built, with `error` under it in the error colour.
// Enter calls `model.submit`; Escape, or a click elsewhere, calls `model.cancel`. The program answers by listing the
// tree without the editing row, or by setting `error` to keep it open. Give the row a key of its own. When the row may be
// out of view, call `scroll_to` with the list this returns once the tree has been listed and a frame has run.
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
//
// A new name typed in a row of its own:
//
// ```jai
// Naming :: struct {
//     name: Text_Edit;
//     created: string;
// }
//
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// naming: Naming;
// defer free(*naming.name);
// mount(*ui, *naming, (n: *Naming) {
//     model := Tree_Model.{ data = n };
//
//     model.count = (data: *void) -> int {
//         return 2;
//     };
//     model.item = (data: *void, index: int) -> Tree_Item {
//         n := cast(*Naming) data;
//
//         if index == 1 return .{ key = 2, depth = 1, icon = .FILE, edit = *n.name };
//
//         return .{ key = 1, label = "src", icon = .FOLDER, expandable = true };
//     };
//     model.submit = (data: *void, key: u64) {
//         n := cast(*Naming) data;
//         n.created = copy_string(contents(*n.name));
//     };
//
//     tree_view(model);
// });
// frame(*ui);
// frame(*ui);
// send_text(*ui, "lib.jai");
// send_key(*ui, .ENTER);
// frame(*ui);
// assert(naming.created == "lib.jai");
// free(naming.created.data);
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
    index: *Signal(int); // where the row is in the list now
    field_input: Input_Handler; // an editing row: the field's own handler, called after ours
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
    row.index = slot.index;
    on_cleanup(row, (row: *Tree_Row) {
        free(row.label.data);
    });

    if item.edit {
        tree_edit_build(row, item);
        return;
    }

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

// The row of a name being typed: room for the chevron, the icon and a field, with the error under it.
tree_edit_build :: (entry: *Tree_Row, item: Tree_Item) {
    t := theme();

    for column(.{}) {
        for row(.{ padding_x = t.padding + item.depth * 14.0, padding_y = t.item_padding, gap = t.gap - 2, align = .CENTER }) {
            icon(.NONE, .{ size = t.icon_size, muted = true });
            icon(item.icon, .{ size = t.control_size - 1, color = item.icon_color, muted = item.icon_color.a == 0 });

            field := text_field(item.edit, .{ grow = 1, on_submit = handler(entry, tree_edit_submit), compact = true });

            entry.node = field;
            entry.field_input = field.on_input;
            field.on_input = .{ tree_edit_input, entry };

            focus_node(context.ui, field);
        }

        show(entry, (entry: *Tree_Row) -> bool {
            return tree_edit_error(entry).count > 0;
        }, (entry: *Tree_Row) {
            t := theme();

            // Under the field: past the chevron's room and the icon.
            for row(.{ padding_x = t.padding + entry.depth * 14.0 + t.icon_size + t.control_size - 1 + 2 * (t.gap - 2) }) {
                label(entry, tree_edit_error, .{ color = theme().error });
            }
        });
    }
}

// What is wrong with the name now: the row's item is asked again, so the answer follows the program's signals.
tree_edit_error :: (row: *Tree_Row) -> string {
    model := row.state.model;
    index := get(row.index);

    // The tree may have changed under a row that is about to go: then it has no error to show.
    if index >= model.count(model.data) return "";

    item := model.item(model.data, index);

    return ifx item.key == row.key then item.error else "";
}

tree_edit_submit :: (row: *Tree_Row) {
    model := row.state.model;

    if model.submit model.submit(model.data, row.key);
}

tree_edit_cancel :: (row: *Tree_Row) {
    model := row.state.model;

    if model.cancel model.cancel(model.data, row.key);
}

// Escape leaves the name; every other key is the field's, and losing focus (a click elsewhere) leaves it too.
tree_edit_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    row := cast(*Tree_Row) data;

    if event.kind == .KEY && event.key == .ESCAPE {
        tree_edit_cancel(row);
        return;
    }

    if row.field_input.proc row.field_input.proc(row.field_input.data, ui, node, event);

    if event.kind == .FOCUS_LOST tree_edit_cancel(row);
}
