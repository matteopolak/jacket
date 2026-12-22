// Panes in rows and columns that split further: the editor groups of a code editor, where a tab dropped on the edge of
// a group splits it and a group with nothing left closes.

// One node of a `Split_Tree`: a leaf, or a split of two nodes.
Split_Node :: struct {
    parent: *Split_Node;
    first: *Split_Node; // a split: the left or top side
    second: *Split_Node;
    leaf: int; // a leaf: its id
    horizontal: bool; // a split: the sides are side by side
    ratio: float; // a split: the first side's share of the room beside the divider
    container: *Node; // a split: its widget, while shown
}

// The shape of panes: leaves with ids the app picks, and splits that give their first side a share of the room. Make it
// with `split_tree`, change it with `split_leaf` and `split_remove`, show it with `split_view` and keep it with
// `split_tree_save`.
//
// The divider between two sides drags, and a window that grows or shrinks keeps every share, so a pane that is two thirds
// of the area stays two thirds. The `Dock` keeps the size of its side panes instead, which suits a file tree or a
// terminal; use a split tree for panes that are peers.
//
// ```jai
// tree := split_tree(0);
// defer free(*tree);
// assert(split_leaf(*tree, 0, .RIGHT, 1));
// assert(split_leaf(*tree, 1, .BOTTOM, 2));
// assert(split_count(*tree) == 3);
// assert(split_remove(*tree, 1) == 2); // 2 takes the room of 1
// ```
Split_Tree :: struct {
    root: *Split_Node;
    shape: *Signal(int); // counted up when the shape changes, so the view builds again; set while a `split_view` shows the tree
}

// The smallest a pane gets when the divider is dragged, in points.
SPLIT_MIN_PANE :: 80.0;

// A tree of one leaf. Release it with `free`.
//
// - leaf: the id of the leaf, 0 or more.
//
// ```jai
// tree := split_tree(3);
// defer free(*tree);
// assert(split_has(*tree, 3) && split_count(*tree) == 1);
// ```
split_tree :: (leaf: int) -> Split_Tree {
    assert(leaf >= 0, "a split tree leaf id is 0 or more");

    node := New(Split_Node);
    node.leaf = leaf;

    return .{ root = node };
}

// Release the nodes. Free the UI that shows the tree first, or stop showing it.
free :: (tree: *Split_Tree) {
    free_split_nodes(tree.root);
    tree.root = null;
}

// Whether a leaf with this id is in the tree.
//
// ```jai
// tree := split_tree(0);
// defer free(*tree);
// assert(split_has(*tree, 0) && !split_has(*tree, 1));
// ```
split_has :: (tree: *Split_Tree, leaf: int) -> bool {
    return find_split_leaf(tree.root, leaf) != null;
}

// How many leaves the tree has.
//
// ```jai
// tree := split_tree(0);
// defer free(*tree);
// split_leaf(*tree, 0, .LEFT, 1);
// assert(split_count(*tree) == 2);
// ```
split_count :: (tree: *Split_Tree) -> int {
    return count_split_leaves(tree.root);
}

// The ids of the leaves from left to right and top to bottom. The array lives in temporary storage.
//
// ```jai
// tree := split_tree(0);
// defer free(*tree);
// split_leaf(*tree, 0, .LEFT, 1);
// leaves := split_leaves(*tree);
// assert(leaves.count == 2 && leaves[0] == 1 && leaves[1] == 0);
// ```
split_leaves :: (tree: *Split_Tree) -> [] int {
    leaves: [..] int;
    leaves.allocator = temp;

    collect_split_leaves(tree.root, *leaves);

    return leaves;
}

// The share of its parent split that a leaf's side takes, 0 to 1; 1 for the only leaf, 0 for an id the tree does not have.
//
// ```jai
// tree := split_tree(0);
// defer free(*tree);
// split_leaf(*tree, 0, .RIGHT, 1);
// assert(split_share(*tree, 0) == 0.5);
// ```
split_share :: (tree: *Split_Tree, leaf: int) -> float {
    node := find_split_leaf(tree.root, leaf);

    if !node return 0;
    if !node.parent return 1;

    return ifx node.parent.first == node then node.parent.ratio else 1 - node.parent.ratio;
}

// Split a leaf in two: the leaf keeps one side and the new leaf takes the other, half the room each.
//
// - tree: the tree.
// - leaf: the leaf to split.
// - zone: the side the new leaf goes on. `.CENTER` is not a side.
// - new_leaf: the id of the new leaf, 0 or more and not in the tree.
//
// Returns whether it split: it does not for a leaf that is not in the tree, a new id that is, or `.CENTER`.
//
// ```jai
// tree := split_tree(0);
// defer free(*tree);
// assert(split_leaf(*tree, 0, .RIGHT, 1));
// assert(!split_leaf(*tree, 0, .RIGHT, 1)); // 1 is taken
// assert(!split_leaf(*tree, 0, .CENTER, 2));
// ```
split_leaf :: (tree: *Split_Tree, leaf: int, zone: Drop_Zone, new_leaf: int) -> bool {
    if zone == .CENTER || new_leaf < 0 || split_has(tree, new_leaf) return false;

    node := find_split_leaf(tree.root, leaf);

    if !node return false;

    fresh := New(Split_Node);
    fresh.leaf = new_leaf;

    branch := New(Split_Node);
    branch.horizontal = zone == .LEFT || zone == .RIGHT;
    branch.ratio = 0.5;
    branch.parent = node.parent;

    new_first := zone == .LEFT || zone == .TOP;

    branch.first = ifx new_first then fresh else node;
    branch.second = ifx new_first then node else fresh;

    replace_split_node(tree, node, branch);
    node.parent = branch;
    fresh.parent = branch;

    changed_split_tree(tree);

    return true;
}

// Take a leaf out. Its sibling takes the room, and a split with one side left collapses into it.
//
// - tree: the tree.
// - leaf: the leaf to remove.
//
// Returns the id of the leaf that is now next to where it was, or -1 when nothing changed: the leaf is the only one, or is
// not in the tree.
//
// ```jai
// tree := split_tree(0);
// defer free(*tree);
// split_leaf(*tree, 0, .RIGHT, 1);
// assert(split_remove(*tree, 1) == 0);
// assert(split_remove(*tree, 0) == -1); // the last one stays
// ```
split_remove :: (tree: *Split_Tree, leaf: int) -> int {
    node := find_split_leaf(tree.root, leaf);

    if !node || !node.parent return -1;

    parent := node.parent;
    sibling := ifx parent.first == node then parent.second else parent.first;

    // The leaf beside the gap: the sibling's nearest edge.
    neighbour := sibling;

    while neighbour.first neighbour = ifx parent.first == node then neighbour.first else neighbour.second;

    replace_split_node(tree, parent, sibling);
    free(node);
    free(parent);

    changed_split_tree(tree);

    return neighbour.leaf;
}

// The tree as JSON. A leaf is `{"leaf":2}`; a split is `{"axis":"horizontal","ratio":0.4,"first":...,"second":...}`,
// where `ratio` is the first side's share. Release the text with `free`.
//
// - tree: the tree.
// - pretty: indent the text.
//
// ```jai
// tree := split_tree(0);
// defer free(*tree);
// split_leaf(*tree, 0, .RIGHT, 1);
// text := split_tree_save(*tree);
// defer free(text);
// assert(text == "{\"axis\":\"horizontal\",\"ratio\":0.5,\"first\":{\"leaf\":0},\"second\":{\"leaf\":1}}");
// ```
split_tree_save :: (tree: *Split_Tree, pretty := false) -> string {
    document := split_node_to_json(tree.root);

    defer Json.free_json(*document);

    return Json.to_json(document, pretty);
}

// Replace the tree with one written by `split_tree_save`. On an error nothing changes.
//
// - tree: the tree.
// - text: the JSON.
// - leaves: how many leaf ids the app has. The text may use ids 0 up to this, each once.
//
// Returns an error message, empty when all went well.
//
// ```jai
// tree := split_tree(0);
// defer free(*tree);
// error := split_tree_load(*tree, "{\"axis\":\"vertical\",\"ratio\":0.25,\"first\":{\"leaf\":2},\"second\":{\"leaf\":0}}", 4);
// assert(error == "" && split_count(*tree) == 2 && split_share(*tree, 2) == 0.25);
// assert(split_tree_load(*tree, "{\"leaf\":9}", 4) != ""); // 9 is not an id
// ```
split_tree_load :: (tree: *Split_Tree, text: string, leaves: int) -> string {
    document, parsed := Json.from_json(Json.Json_Value, text);

    defer Json.free_json(*document);

    if parsed.kind != .NONE return tprint("split tree: %", parsed.message);

    seen: [..] bool;
    seen.allocator = temp;
    array_resize(*seen, max(leaves, 0));

    root, error := split_node_from_json(*document, *seen, 0);

    if error != "" return error;

    free_split_nodes(tree.root);
    tree.root = root;
    changed_split_tree(tree);

    return "";
}

// Show a tree: its leaves side by side and stacked as it says, with a divider between the sides that drags. Call it inside
// `mount` or a pane's builder, in the container that should hold the tree, which it fills.
//
// - tree: the tree. It must outlive the widgets. Changing its shape builds the leaves again.
// - data: passed to `build`. It must outlive the widgets.
// - build: declares the widgets of the leaf with this id. It runs again when the shape changes, so keep state in signals.
//
// ```jai
// ui := headless(.{ width = 400, height = 200 });
// defer free(*ui);
// tree := split_tree(0);
// defer free(*tree);
// split_leaf(*tree, 0, .RIGHT, 1);
// mount(*ui, *tree, (tree: *Split_Tree) {
//     split_view(tree, tree, (tree: *Split_Tree, leaf: int) {
//         label(tprint("leaf %", leaf));
//     });
// });
// frame_all(*ui);
// assert(find_label(*ui, "leaf 1").rect.x > find_label(*ui, "leaf 0").rect.x);
// ```
split_view :: (tree: *Split_Tree, data: *$T, build: (data: *T, leaf: int)) -> *Node {
    assert(tree.root != null, "split_view needs a tree that has not been freed");

    host := begin_container(.VERTICAL, .GROUP, .{ grow = 1, clip = true });

    defer end_container(context.ui);

    view := scoped_new(Split_View);
    view.tree = tree;
    view.data = data;
    view.build = cast((data: *void, leaf: int)) build;
    view.host = host;
    view.shape = signal(0);
    tree.shape = view.shape;

    on_cleanup(view, (view: *Split_View) {
        if view.tree.shape == view.shape view.tree.shape = null;
    });

    effect(view, (view: *Split_View) {
        get(view.shape);

        build_in(view.host, view, (erased: *void) {
            view := cast(*Split_View) erased;

            build_split_node(view, view.tree.root);
        });
    });

    return host;
}

#scope_module

MAX_SPLIT_DEPTH :: 64;

Split_View :: struct {
    tree: *Split_Tree;
    data: *void;
    build: (data: *void, leaf: int);
    host: *Node;
    shape: *Signal(int);
}

Split_Divider :: struct {
    node: *Split_Node;
}

changed_split_tree :: (tree: *Split_Tree) {
    if tree.shape set(tree.shape, peek(tree.shape) + 1);
}

find_split_leaf :: (node: *Split_Node, leaf: int) -> *Split_Node {
    if !node return null;
    if !node.first return ifx node.leaf == leaf then node else null;

    found := find_split_leaf(node.first, leaf);

    return ifx found then found else find_split_leaf(node.second, leaf);
}

count_split_leaves :: (node: *Split_Node) -> int {
    if !node return 0;
    if !node.first return 1;

    return count_split_leaves(node.first) + count_split_leaves(node.second);
}

collect_split_leaves :: (node: *Split_Node, into: *[..] int) {
    if !node return;

    if !node.first {
        array_add(into, node.leaf);
        return;
    }

    collect_split_leaves(node.first, into);
    collect_split_leaves(node.second, into);
}

// Put `with` where `node` is in its parent, or at the root.
replace_split_node :: (tree: *Split_Tree, node: *Split_Node, with: *Split_Node) {
    parent := node.parent;

    with.parent = parent;

    if !parent tree.root = with;
    else if parent.first == node parent.first = with;
    else parent.second = with;
}

free_split_nodes :: (node: *Split_Node) {
    if !node return;

    free_split_nodes(node.first);
    free_split_nodes(node.second);
    free(node);
}

build_split_node :: (view: *Split_View, node: *Split_Node) {
    if !node.first {
        begin_container(.VERTICAL, .GROUP, .{ grow = 1, clip = true });
        view.build(view.data, node.leaf);
        end_container(context.ui);

        return;
    }

    horizontal := node.horizontal;
    container := begin_container(ifx horizontal then Layout_Axis.HORIZONTAL else .VERTICAL, .SPLIT, .{ grow = 1 });

    defer end_container(context.ui);

    container.split_ratio = node.ratio;
    node.container = container;

    begin_container(.VERTICAL, .GROUP, .{ grow = 1, clip = true });
    build_split_node(view, node.first);
    end_container(context.ui);

    bar := widget(.LEAF, .SEPARATOR, .{});
    bar.pointer = true;
    bar.animated = true;
    bar.cursor = ifx horizontal then Cursor_Kind.RESIZE_HORIZONTAL else Cursor_Kind.RESIZE_VERTICAL;
    bar.paint = divider_paint;
    bar.measure = (ui: *UI_State, node: *Node) -> Vec2 {
        size := theme().divider_size;

        return ifx node.parent.axis == .HORIZONTAL then Vec2.{ size, 0 } else Vec2.{ 0, size };
    };

    divider := scoped_new(Split_Divider);
    divider.node = node;
    bar.on_input = .{ split_divider_input, divider };

    begin_container(.VERTICAL, .GROUP, .{ grow = 1, clip = true });
    build_split_node(view, node.second);
    end_container(context.ui);
}

split_divider_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    divider := cast(*Split_Divider) data;

    if event.kind != .MOUSE_MOVE && event.kind != .MOUSE_DOWN return;

    split := divider.node;
    container := split.container;

    if !container return;

    horizontal := split.horizontal;
    bar := root_ui(ui).theme_value.divider_size;
    pointer := ifx horizontal then ui.input.mouse_x else ui.input.mouse_y;
    origin := ifx horizontal then container.rect.x else container.rect.y;
    extent := ifx horizontal then container.rect.w else container.rect.h;
    room := extent - bar;

    if room <= 0 return;

    low := min(SPLIT_MIN_PANE, room / 2);
    first := clamp(pointer - origin - floor(bar / 2), low, room - low);

    split.ratio = first / room;
    container.split_ratio = split.ratio;
    mark_arrange(container);
}

split_node_to_json :: (node: *Split_Node) -> Json.Json_Value {
    value := Json.json_object();

    if !node.first {
        Json.set(*value, "leaf", Json.json_int(node.leaf));
        return value;
    }

    Json.set(*value, "axis", Json.json_string(ifx node.horizontal then "horizontal" else "vertical"));
    Json.set(*value, "ratio", Json.json_float(cast(float64) node.ratio));
    Json.set(*value, "first", split_node_to_json(node.first));
    Json.set(*value, "second", split_node_to_json(node.second));

    return value;
}

// A node from JSON, and an error message, empty when all went well. `seen` marks the ids used.
split_node_from_json :: (value: *Json.Json_Value, seen: *[..] bool, depth: int) -> *Split_Node, string {
    if value.kind != .OBJECT return null, "split tree: a node must be an object";
    if depth > MAX_SPLIT_DEPTH return null, "split tree: nested too deeply";

    leaf := Json.get(value, "leaf");

    if leaf {
        number, ok := Json.as_s64(leaf);
        id := cast(int) number;

        if !ok || id < 0 || id >= seen.count return null, "split tree: \"leaf\" is an id the app has";
        if seen.*[id] return null, tprint("split tree: leaf % is used twice", id);

        seen.*[id] = true;

        node := New(Split_Node);
        node.leaf = id;

        return node, "";
    }

    axis := Json.get(value, "axis");
    first_value := Json.get(value, "first");
    second_value := Json.get(value, "second");

    if !axis || !first_value || !second_value return null, "split tree: a node needs \"leaf\", or \"axis\", \"first\" and \"second\"";

    text, ok := Json.as_string(axis);

    if !ok || (text != "horizontal" && text != "vertical") return null, "split tree: \"axis\" is \"horizontal\" or \"vertical\"";

    first, error := split_node_from_json(first_value, seen, depth + 1);

    if error != "" {
        free_split_nodes(first);
        return null, error;
    }

    second: *Split_Node;
    second, error = split_node_from_json(second_value, seen, depth + 1);

    if error != "" {
        free_split_nodes(first);
        free_split_nodes(second);
        return null, error;
    }

    branch := New(Split_Node);
    branch.horizontal = text == "horizontal";
    branch.ratio = clamp(json_number(value, "ratio", 0.5), 0.05, 0.95);
    branch.first = first;
    branch.second = second;
    first.parent = branch;
    second.parent = branch;

    return branch, "";
}
