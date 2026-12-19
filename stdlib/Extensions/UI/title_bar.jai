// A window that draws its own title bar: the space the system keeps for its controls, the part of the top row
// that drags the window, and the minimize, maximize and close buttons where the program draws them.

// Who draws a window's title bar. INTEGRATED puts the UI's content under it; see `App_Options.title_bar`.
Title_Bar :: enum u8 {
    SYSTEM;
    INTEGRATED;
}

// Marks `node` as part of the window's title bar: where nothing clickable lies, a press drags the window and a double
// click maximizes it. Put it on the top row, such as a `menu_bar`.
//
// ```jai
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for row(.{ height = 30 }) {
//         spacer();
//     }
// });
// frame(*ui);
// bar := find_role(*ui, .GROUP, 1);
// mark_window_drag(bar);
// assert(window_hit_at(*ui, 10, 10) == .CAPTION);
// ```
mark_window_drag :: (node: *Node) {
    node.window_hit = .CAPTION;
}

// Empty space in the top row that drags the window. It grows to fill the row.
//
// ```jai
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for column(.{ grow = 1 }) {
//         for row(.{ height = 30 }) {
//             title_drag_area();
//         }
//
//         label("content");
//     }
// });
// frame(*ui);
// assert(window_hit_at(*ui, 150, 10) == .CAPTION);
// assert(window_hit_at(*ui, 150, 60) == .CLIENT);
// ```
title_drag_area :: () -> *Node {
    node := widget(.LEAF, .GROUP, .{ grow = 1 });

    mark_window_drag(node);

    return node;
}

// Space at the start of the top row for the system's close, minimize and zoom buttons (macOS). Empty elsewhere.
title_leading_inset :: () {
    node := widget(.LEAF, .GROUP, .{});

    node.title_inset = true;
    node.measure = (ui: *UI_State, node: *Node) -> Vec2 {
        return .{ ui.title_insets.left, ui.title_insets.height };
    };

    mark_window_drag(node);
}

// Changes the space the title bar reserves, for example when a window enters full screen, and lays the top row out
// again. `run_app` calls it when the window reports other insets.
//
// ```jai
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// ui.title_insets = .{ height = 28, left = 70 };
// mount(*ui, *ui, (u: *UI_State) {
//     for row(.{}) {
//         title_leading_inset();
//         button("File");
//     }
// });
// frame(*ui);
// assert(find_role(*ui, .BUTTON).rect.x >= 70);
// set_title_insets(*ui, .{});
// frame(*ui);
// assert(find_role(*ui, .BUTTON).rect.x < 20);
// ```
set_title_insets :: (ui: *UI_State, insets: Title_Insets) {
    // jailint: allow(float_equality): the insets are copied from the window, so equal means unchanged
    if insets.height == ui.title_insets.height && insets.left == ui.title_insets.left && insets.right == ui.title_insets.right return;

    ui.title_insets = insets;

    if ui.root remeasure_title_insets(ui.root);
}

// The minimize, maximize and close buttons, for platforms that leave them to the program (Windows). Draws nothing
// where the system keeps its own. Put it at the end of the top row.
window_controls :: () {
    ui := context.ui;

    if ui.title_insets.right <= 0 return;

    for kind: Window_Hit.[.MINIMIZE, .MAXIMIZE, .CLOSE] {
        icon: Icon;
        action: Window_Action;
        tip: string;

        if kind == {
            case .MINIMIZE;
                icon = .MINUS;
                action = .MINIMIZE;
                tip = "Minimize";
            case .MAXIMIZE;
                icon = .RECT_TOOL;
                action = .TOGGLE_MAXIMIZE;
                tip = "Maximize";
            case;
                icon = .CLOSE;
                action = .CLOSE;
                tip = "Close";
        }

        data := scoped_new(Window_Control);
        data.ui = ui;
        data.action = action;

        node := button("", .{ variant = .SUBTLE, icon = icon, tooltip = tip, on_click = handler(data, (data: *Window_Control) {
            run_window_action(data.ui, data.action);
        }) });

        node.window_hit = kind;
    }
}

// What a point of the window is for the system: the caption, one of the three buttons, or the content.
// `x` and `y` are in the points the pointer events use. Resize edges are the window layer's to add.
//
// ```jai
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// ui.title_insets = .{ height = 30, right = 138 };
// mount(*ui, *ui, (u: *UI_State) {
//     for row(.{ height = 30 }) {
//         title_drag_area();
//         window_controls();
//     }
// });
// frame(*ui);
// assert(window_hit_at(*ui, 20, 10) == .CAPTION);
// assert(window_hit_at(*ui, 290, 10) == .CLOSE);
// ```
window_hit_at :: (ui: *UI_State, x: float, y: float) -> Window_Hit {
    if !ui.root return .CLIENT;

    node := hit_test(ui, x, y);

    if node return node.window_hit;

    if drag_area_at(ui.root, x, y) return .CAPTION;

    return .CLIENT;
}

#scope_module

remeasure_title_insets :: (node: *Node) {
    if node.title_inset invalidate_measure(node);

    for node.children remeasure_title_insets(it);
}

Window_Control :: struct {
    ui: *UI_State;
    action: Window_Action;
}

run_window_action :: (ui: *UI_State, action: Window_Action) {
    if ui.hooks.window_action ui.hooks.window_action(ui.native_window, action);
}

drag_area_at :: (node: *Node, x: float, y: float) -> bool {
    if node.kind != .FRAGMENT && !contains(node.clip, x, y) return false;

    if node.window_hit == .CAPTION && contains(node.rect, x, y) return true;

    for node.children if drag_area_at(it, x, y) return true;

    return false;
}
