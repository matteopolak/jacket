// A UI without a window or a GPU, and helpers to drive and inspect it from tests.

// Options for `headless`.
//
// ```jai
// options := Headless_Options.{ width = 1024, height = 768, scale = 2 };
// ui := headless(options);
// defer free(*ui);
// assert(ui.size.x == 1024);
// ```
Headless_Options :: struct {
    width: float = 800;
    height: float = 600;
    scale: float = 1;
    system_fonts: bool; // load the platform's fonts instead of fixed-width synthetic ones
    animate: bool; // ease hover, press and focus over `transition_seconds`, as a running app does; off, they change at once
    theme: Theme_Mode;
}

// A UI that is not attached to a window. Fonts are synthetic (every character is 0.6 of the font
// size wide) unless `system_fonts` is set, so layouts are the same on every machine. Release it
// with `free`.
//
// - options: window size, scale, fonts and theme.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         label("Clicked");
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "Add") != null);
// ```
headless :: (options: Headless_Options = .{}) -> UI_State {
    ui: UI_State;

    ui.size = .{ options.width, options.height };
    ui.theme_value = default_theme(options.theme);
    set_scale(*ui.text, options.scale);
    ui.system_fonts = options.system_fonts;
    if !options.animate ui.transition_seconds = 0;

    if options.system_fonts {
        error := load_system_fonts(*ui.text);
        assert(error == "", error);
    } else {
        add_synthetic_font(*ui.text);
    }

    return ui;
}

// Change the logical size of the window a UI draws into.
//
// - ui: the UI to resize.
// - width: the new width in points.
// - height: the new height in points.
//
// ```jai
// ui := headless();
// defer free(*ui);
// resize(*ui, 400, 300);
// assert(ui.size.x == 400 && ui.size.y == 300);
// ```
resize :: (ui: *UI_State, width: float, height: float) {
    ui.size = .{ width, height };
    ui.layout_pending = true;
    ui.paint_pending = true;
}

// How `find` picks a node: every field that is set must match.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         label("Clicked");
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// node := find(*ui, .{ role = .BUTTON, match_role = true });
// assert(node != null && node.label == "Add");
// assert(find(*ui, .{ text = "no such text" }) == null);
// ```
Find_Query :: struct {
    label: string; // the node's label
    text: string; // the text it draws
    role: Node_Role;
    match_role: bool; // `role` counts
    index: int; // the nth match, from 0
}

// The first node matching `query`, in tree order, or null.
//
// - ui: the UI to search.
// - query: what the node must match.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         label("Clicked");
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// text := find(*ui, .{ text = "Clicked" });
// assert(text != null);
// ```
find :: (ui: *UI_State, query: Find_Query) -> *Node {
    skipped := 0;
    found := find_in(ui.root, query, *skipped);

    if !found && ui.overlay_root found = find_in(ui.overlay_root, query, *skipped);

    return found;
}

// The first node with this label.
//
// - ui: the UI to search.
// - label: the label to match exactly.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         label("Clicked");
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "Add") != null);
// assert(find_label(*ui, "Remove") == null);
// ```
find_label :: (ui: *UI_State, label: string) -> *Node {
    return find(ui, .{ label = label });
}

// The nth node with this role.
//
// - ui: the UI to search.
// - role: the role to match.
// - index: which match to take, from 0.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         label("Clicked");
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// assert(find_role(*ui, .TEXT).text == "Clicked");
// assert(find_role(*ui, .BUTTON) != null);
// ```
find_role :: (ui: *UI_State, role: Node_Role, index: int = 0) -> *Node {
    return find(ui, .{ role = role, match_role = true, index = index });
}

// Move the pointer to the centre of `node` and click it. The next `frame` applies it and shows the result. `node` must come
// from a frame that has already laid it out.
//
// - ui: the UI to send the click to.
// - node: the node to click. Null does nothing. A node that is clipped away or off-screen fails the test, since the click could not reach it.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         label("Clicked");
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// click(*ui, find_label(*ui, "Add"));
// frame(*ui);
// assert(count == 1);
// ```
click :: (ui: *UI_State, node: *Node, loc := #caller_location) {
    if !node return;

    x := node.rect.x + node.rect.w / 2;
    y := node.rect.y + node.rect.h / 2;
    visible := node.clip;

    // A node the layout has clipped away (scrolled out of view, past its parent's edge, off the window)
    // cannot be hit: the click would reach whatever is there instead, or nothing, and the test would
    // go on as if it had landed.
    reachable := x >= visible.x && x < visible.x + visible.w && y >= visible.y && y < visible.y + visible.h;

    assert(reachable, tprint("%:%: click: the node `%` is clipped away or off-screen (rect %, visible part %); scroll it into view, or run a frame first", loc.fully_pathed_filename, loc.line_number, ifx node.label.count then node.label else node.text, node.rect, visible));

    send_mouse_move(ui, x, y);
    send_mouse_down(ui);
    send_mouse_up(ui);
}

// Click at a point in the window.
//
// - ui: the UI to send the click to.
// - x: horizontal position in points.
// - y: vertical position in points.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         label("Clicked");
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// button_node := find_label(*ui, "Add");
// click_at(*ui, button_node.rect.x + 2, button_node.rect.y + 2);
// frame(*ui);
// assert(count == 1);
// ```
click_at :: (ui: *UI_State, x: float, y: float) {
    send_mouse_move(ui, x, y);
    send_mouse_down(ui);
    send_mouse_up(ui);
}

// The tree as indented text: role, label or text, and the rectangle of each node. Useful as a
// snapshot of a layout.
//
// - ui: the UI to dump.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         label("Clicked");
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// dump := layout_dump(*ui);
// assert(dump.count > 0);
// print("%", dump);
// ```
layout_dump :: (ui: *UI_State) -> string {
    builder: String_Builder;
    dump_node(*builder, ui.root, 0);
    if ui.overlay_root && ui.overlay_root.children.count dump_node(*builder, ui.overlay_root, 0);
    return builder_to_string(*builder,, temp);
}

#scope_file

// What names the node to a query: its label, or the text of a text node, which has no label of its own.
label_of :: (node: *Node) -> string {
    if node.label.count return node.label;
    if node.kind == .TEXT return node.text;
    return "";
}

find_in :: (node: *Node, query: Find_Query, skipped: *int) -> *Node {
    matches := node.kind != .FRAGMENT;
    if query.label.count && label_of(node) != query.label matches = false;
    if query.text.count && node.text != query.text matches = false;
    if query.match_role && node.role != query.role matches = false;
    if !query.label.count && !query.text.count && !query.match_role matches = false;

    if matches {
        if skipped.* == query.index return node;
        skipped.* += 1;
    }

    for node.children {
        found := find_in(it, query, skipped);
        if found return found;
    }

    return null;
}

dump_node :: (builder: *String_Builder, node: *Node, depth: int) {
    if node.kind == .FRAGMENT {
        for node.children dump_node(builder, it, depth);
        return;
    }

    for 1..depth append(builder, "  ");

    print_to_builder(builder, "% ", node.role);

    if node.text.count print_to_builder(builder, "\"%\" ", node.text);
    else if node.label.count print_to_builder(builder, "\"%\" ", node.label);

    r := node.rect;

    print_to_builder(builder, "[% % % %]\n", cast(int) round_half_up(r.x), cast(int) round_half_up(r.y), cast(int) round_half_up(r.w), cast(int) round_half_up(r.h));

    for node.children dump_node(builder, it, depth + 1);
}
