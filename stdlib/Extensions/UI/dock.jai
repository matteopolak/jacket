// Docking: panes in tab groups and splits that the user rearranges, and can pull out into windows.
//
// The app registers panes by a stable id with `dock_pane` and puts one `dock_view` in its main
// window. The user drags a tab to reorder it, onto the middle of another group to join it, or onto
// an edge to split that group. A tab dropped outside every window, a double click on a tab or the
// pop-out button moves the pane into a window of its own; dropping a tab of that window back on a
// dock puts it back. `dock_save` and `dock_load` keep the arrangement as JSON.
//
// A structure change builds the panes of the dock's windows again; picking another tab builds only
// that group. Keep what a pane must remember in the app's own signals, not in its widgets.
//
// A tab drag is cancelled, and the dock stays as it is, when the dragged tab is built again (a pane
// added, retitled or selected in its group) or closed, or a window or group the drag is over goes away.

// Where a pane goes relative to a group: into its tabs, or beside it.
//
// It is `Drop_Zone`: `.CENTER` joins the group's tabs, the edges split it.
//
// ```jai
// assert(Dock_Zone.LEFT != Dock_Zone.CENTER);
// ```
Dock_Zone :: Drop_Zone;

// Which theme colour a docked panel is drawn in, when the dock shows its groups as panels.
//
// ```jai
// assert(Dock_Surface.SIDEBAR != Dock_Surface.EDITOR);
// ```
Dock_Surface :: enum u8 {
    PANEL; // `Theme.panel`: the terminal, the problems list and other docked views
    SIDEBAR; // `Theme.sidebar`
    EDITOR; // `Theme.editor_surface`
    NONE; // no panel for the group: the pane draws its own with `begin_panel`
}

// The docking layout of a UI. Make it with `create_dock`; it lives as long as the UI.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// assert(dock_is_open(dock, "missing") == false);
// ```
Dock :: struct {
    ui: *UI_State; // the first window's UI
    panes: [..] *Dock_Pane;
    areas: [..] *Dock_Area; // the first is the main window's
    dead: [..] *Dock_Area; // closed areas, freed once nothing is left to run that could read them
    dead_nodes: [..] *Dock_Node; // groups and splits taken out of their trees, freed with them
    drag: Dock_Drag;
    panels: bool; // each group is a rounded panel on the window, with a gap around it; see `dock_panels`
}

// Make the dock of a UI. Register panes with `dock_pane`, place them with `dock_load` (or leave
// them in one group) and show it with `dock_view`.
//
// - ui: the first window's UI.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "scene", "Scene", *ui, (u: *UI_State) {
//     label("a scene");
// });
// mount(*ui, dock, (d: *Dock) {
//     dock_view(d);
// });
// frame_all(*ui);
// assert(find_label(*ui, "a scene") != null);
// ```
create_dock :: (ui: *UI_State) -> *Dock {
    owner := root_ui(ui);

    push_ui(owner);
    defer pop_ui();

    dock := New(Dock);
    dock.ui = owner;

    main := New(Dock_Area);
    main.dock = dock;
    main.window = MAIN_WINDOW;
    array_add(*dock.areas, main);

    // The UI frees its windows before its root scope, so no widget outlives the dock.
    erased: *void = dock;

    on_cleanup(erased, (erased: *void) {
        free_dock(cast(*Dock) erased);
    });

    return dock;
}

// Add a pane, or change the title and builder of the pane with this id. A new pane starts as the last
// tab of the first group of the main window. `dock_load` moves it.
//
// - dock: the dock.
// - id: names the pane in saved layouts, so keep it the same between runs. It is copied.
// - title: the tab's caption. It is copied.
// - app: passed to `build`. It must outlive the dock.
// - build: declares the pane's widgets. It runs again when the pane is rebuilt, so keep state in signals.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "log", "Log", *ui, (u: *UI_State) {
//     label("log text");
// });
// assert(dock_is_open(dock, "log"));
// ```
dock_pane :: (dock: *Dock, id: string, title: string, app: *$T, build: (app: *T)) {
    reap_dead(dock);

    pane := find_pane(dock, id);
    created := !pane;

    if created {
        pane = New(Dock_Pane);
        pane.id = copy_string(id);
        array_add(*dock.panes, pane);
    } else {
        free(pane.title.data);
    }

    pane.title = copy_string(title);
    pane.app = app;
    pane.build = cast((data: *void)) build;

    if created {
        append_to_main(dock, pane);
    } else {
        touch_pane(dock, pane);
    }
}

// Draw every group of the dock as a rounded panel on the window: a background of its pane's `dock_surface` colour, the
// corners of `Theme.panel_radius`, and `Theme.panel_gap` around and between the panels, so the window's own background
// shows in the gaps. Call it before `dock_view`. Without it a dock draws flat, as the engine editor's does.
//
// - dock: the dock.
// - on: whether to draw panels.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "scene", "Scene", *ui, (u: *UI_State) {
//     label("a scene");
// });
// dock_panels(dock, true);
// mount(*ui, dock, (d: *Dock) {
//     dock_view(d);
// });
// frame_all(*ui);
// assert(find_label(*ui, "a scene").rect.x >= default_theme().panel_gap);
// ```
dock_panels :: (dock: *Dock, on := true) {
    dock.panels = on;
}

// Choose the theme colour of a pane's panel (see `dock_panels`). A group takes the colour of its selected pane. It is not
// saved; call it after `dock_pane`.
//
// - dock: the dock.
// - id: the pane. An id with no pane changes nothing.
// - surface: which colour.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "files", "Files", *ui, (u: *UI_State) {});
// dock_surface(dock, "files", .SIDEBAR);
// ```
dock_surface :: (dock: *Dock, id: string, surface: Dock_Surface) {
    pane := find_pane(dock, id);

    if !pane return;

    pane.surface = surface;

    group := locate(dock, pane);

    if group touch_group(group);
}

// Show a pane with no tab header when it is alone in its group, the way an editor area shows only its own
// document tabs. The header comes back when another pane joins the group, so the tabs can still be dragged apart.
// It is not saved; call it after `dock_pane`.
//
// - dock: the dock.
// - id: the pane. An id with no pane changes nothing.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "scene", "Scene", *ui, (u: *UI_State) {
//     label("a scene");
// });
// dock_hide_header(dock, "scene");
// mount(*ui, dock, (d: *Dock) {
//     dock_view(d);
// });
// frame_all(*ui);
// assert(find_label(*ui, "Scene") == null && find_label(*ui, "a scene") != null);
// ```
dock_hide_header :: (dock: *Dock, id: string) {
    pane := find_pane(dock, id);

    if !pane return;

    pane.headerless = true;

    group := locate(dock, pane);

    if group touch_group(group);
}

// Mark the pane that takes the space a window gains or gives up, the scene or game view of an editor.
// Splits that hold it keep the size of their other side, so the side panes stay as they are while
// the window resizes, until the central pane reaches its smallest. Without one, the larger side of
// each split takes the change. It is not saved; call it after `dock_pane` and before `dock_load`.
//
// - dock: the dock.
// - id: the pane. An id with no pane changes nothing.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "scene", "Scene", *ui, (u: *UI_State) {});
// dock_central(dock, "scene");
// ```
dock_central :: (dock: *Dock, id: string) {
    target := find_pane(dock, id);

    if !target return;

    for dock.panes it.central = it == target;
}

// Show the dock in the current window. Call it once, inside `mount`, in the main window; the
// windows the dock opens show their own part.
//
// - dock: the dock.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "scene", "Scene", *ui, (u: *UI_State) {
//     label("scene body");
// });
// mount(*ui, dock, (d: *Dock) {
//     for column(.{ padding = 4 }) {
//         label("Editor");
//         dock_view(d);
//     }
// });
// frame_all(*ui);
// assert(find_label(*ui, "scene body") != null);
// ```
dock_view :: (dock: *Dock) -> *Node {
    return build_area(dock.areas[0]);
}

// Whether a pane with this id is registered and shown in a window.
//
// - dock: the dock.
// - id: the pane's id.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "log", "Log", *ui, (u: *UI_State) {});
// assert(dock_is_open(dock, "log"));
// dock_close_pane(dock, "log");
// assert(!dock_is_open(dock, "log"));
// ```
dock_is_open :: (dock: *Dock, id: string) -> bool {
    pane := find_pane(dock, id);

    return pane != null && locate(dock, pane) != null;
}

// Make a pane the selected tab of its group. If it is closed, show it again first.
//
// - dock: the dock.
// - id: the pane's id.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "a", "A", *ui, (u: *UI_State) {});
// dock_pane(dock, "b", "B", *ui, (u: *UI_State) {});
// dock_select(dock, "a");
// assert(dock_selected(dock, "a"));
// ```
dock_select :: (dock: *Dock, id: string) {
    reap_dead(dock);

    pane := find_pane(dock, id);

    if !pane return;

    group := locate(dock, pane);

    if !group {
        append_to_main(dock, pane);
        return;
    }

    for group.panes if it == pane group.active = it_index;

    touch_group(group);
}

// Whether a pane is the selected tab of its group.
//
// - dock: the dock.
// - id: the pane's id.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "a", "A", *ui, (u: *UI_State) {});
// assert(dock_selected(dock, "a"));
// ```
dock_selected :: (dock: *Dock, id: string) -> bool {
    pane := find_pane(dock, id);

    if !pane return false;

    group := locate(dock, pane);

    return group != null && group.panes[group.active] == pane;
}

// Close a pane's tab. The pane stays registered; `dock_select` shows it again. A window left
// without panes closes.
//
// - dock: the dock.
// - id: the pane's id.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "a", "A", *ui, (u: *UI_State) {});
// dock_close_pane(dock, "a");
// assert(!dock_is_open(dock, "a"));
// dock_select(dock, "a");
// assert(dock_is_open(dock, "a"));
// ```
dock_close_pane :: (dock: *Dock, id: string) {
    reap_dead(dock);

    pane := find_pane(dock, id);

    if !pane return;

    group := locate(dock, pane);

    if !group return;

    source := area_of(dock, group);
    structural := take_pane(dock, pane);

    refresh_after_take(dock, source, group, structural);
}

// Take a pane away for good: its tab closes and its id is forgotten, so a later `dock_pane` with the same id makes a new
// pane at the end of the main window's first group. Nothing happens for an id that is not registered. Use it for a pane
// whose code is gone; `dock_close_pane` keeps the pane registered.
//
// - dock: the dock.
// - id: the pane's id.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "a", "A", *ui, (u: *UI_State) {});
// dock_remove_pane(dock, "a");
// assert(!dock_is_open(dock, "a"));
// dock_select(dock, "a"); // not registered any more: nothing to show
// assert(!dock_is_open(dock, "a"));
// ```
dock_remove_pane :: (dock: *Dock, id: string) {
    dock_close_pane(dock, id);

    for dock.panes {
        if it.id != id continue;

        free(it.id.data);
        free(it.title.data);
        free(it);
        array_ordered_remove_by_index(*dock.panes, it_index);

        return;
    }
}

// Move a pane next to another pane's group: into its tabs, or splitting it on one side. A closed pane is opened there.
//
// - dock: the dock.
// - id: the pane to move.
// - beside: the id of a pane that is shown. The pane goes to its group.
// - zone: where in that group.
// - index: for `.CENTER`, the tab position (0: first, -1: last).
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "a", "A", *ui, (u: *UI_State) {});
// dock_pane(dock, "b", "B", *ui, (u: *UI_State) {});
// dock_move(dock, "b", "a", .RIGHT);
// assert(dock_save(dock).count > 0);
// ```
dock_move :: (dock: *Dock, id: string, beside: string, zone: Dock_Zone, index: int = -1) {
    reap_dead(dock);

    pane := find_pane(dock, id);
    other := find_pane(dock, beside);

    if !pane || !other || pane == other return;

    target := locate(dock, other);

    if !target return;

    // A closed pane is opened where it can be taken from, then placed.
    if !locate(dock, pane) append_to_main(dock, pane);

    move_pane(dock, pane, target, zone, index);
}

// Move a pane into a window of its own, with its content's top left at a point on the screen.
// Returns the new window, or the pane's window if it is already alone in one.
//
// - dock: the dock.
// - id: the pane to move.
// - x: the screen position, in points.
// - y: the screen position, in points.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "a", "A", *ui, (u: *UI_State) {});
// dock_pane(dock, "b", "B", *ui, (u: *UI_State) {});
// window := dock_detach(dock, "b", 500, 40);
// assert(window != MAIN_WINDOW);
// assert(dock_window(dock, "b") == window);
// ```
dock_detach :: (dock: *Dock, id: string, x: float, y: float) -> Window_Id {
    reap_dead(dock);

    pane := find_pane(dock, id);

    if !pane return .{};

    return detach_pane(dock, pane, x, y);
}

// The window a pane is shown in, or no window (`Window_Id.{}`) if it is closed.
//
// - dock: the dock.
// - id: the pane's id.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "a", "A", *ui, (u: *UI_State) {});
// assert(dock_window(dock, "a") == MAIN_WINDOW);
// ```
dock_window :: (dock: *Dock, id: string) -> Window_Id {
    pane := find_pane(dock, id);

    if !pane return .{};

    group := locate(dock, pane);

    if !group return .{};

    return area_of(dock, group).window;
}

// Put every pane of a window the dock opened back into the main window, and close the window. This is
// what closing the window's frame does.
//
// - dock: the dock.
// - window: a window `dock_detach` or a drag opened. The main window is left alone.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "a", "A", *ui, (u: *UI_State) {});
// dock_pane(dock, "b", "B", *ui, (u: *UI_State) {});
// window := dock_detach(dock, "b", 500, 40);
// dock_redock(dock, window);
// assert(dock_window(dock, "b") == MAIN_WINDOW);
// ```
dock_redock :: (dock: *Dock, window: Window_Id) {
    reap_dead(dock);

    area := area_for_window(dock, window);

    if !area || area == dock.areas[0] return;

    redock_area(dock, area);
    close(dock.ui, window);
}

// The layout as JSON: the splits and tab groups of the main window and of each window the dock
// opened, with the ids of their panes. Release the text with `free`.
//
// - dock: the dock.
// - pretty: indent the text.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "a", "A", *ui, (u: *UI_State) {});
// text := dock_save(dock);
// defer free(text);
// assert(text == "{\"areas\":[{\"root\":{\"tabs\":[\"a\"],\"active\":0}}]}");
// ```
dock_save :: (dock: *Dock, pretty := false) -> string {
    document := Json.json_object();

    defer Json.free_json(*document);

    areas := Json.json_array();

    for dock.areas {
        entry := Json.json_object();

        if it != dock.areas[0] {
            rect := window_rect(dock.ui, it.window);

            Json.set(*entry, "x", Json.json_int(cast(s64) rect.x));
            Json.set(*entry, "y", Json.json_int(cast(s64) rect.y));
            Json.set(*entry, "width", Json.json_int(cast(s64) rect.w));
            Json.set(*entry, "height", Json.json_int(cast(s64) rect.h));
        }

        if it.root Json.set(*entry, "root", node_to_json(it.root));

        Json.push(*areas, entry);
    }

    Json.set(*document, "areas", areas);

    return Json.to_json(document, pretty);
}

// Replace the layout with one written by `dock_save`. Windows the dock opened are closed and the
// saved ones opened. A pane the text names that is not registered is left out; a registered pane the
// text does not name is closed. On an error nothing changes.
//
// - dock: the dock.
// - text: the JSON.
//
// Returns an error message, empty when all went well.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// dock := create_dock(*ui);
// dock_pane(dock, "a", "A", *ui, (u: *UI_State) {});
// dock_pane(dock, "b", "B", *ui, (u: *UI_State) {});
// text := "{\"areas\":[{\"root\":{\"tabs\":[\"b\", \"a\"], \"active\": 1}}]}";
// error := dock_load(dock, text);
// assert(error == "");
// assert(dock_load(dock, "[]") != "");
// ```
dock_load :: (dock: *Dock, text: string) -> string {
    reap_dead(dock);

    document, parsed := Json.from_json(Json.Json_Value, text);

    defer Json.free_json(*document);

    if parsed.kind != .NONE return tprint("dock layout: %", parsed.message);

    areas := Json.get(*document, "areas");

    if !areas || areas.kind != .ARRAY || areas.items.count == 0 return "dock layout: expected {\"areas\": [...]}";

    for pane: dock.panes pane.mark = false;

    loaded: [..] Loaded_Area;

    defer array_free(loaded);

    error: string;

    for *areas.items {
        entry := Loaded_Area.{ x = json_number(it, "x"), y = json_number(it, "y"), width = json_number(it, "width", 480), height = json_number(it, "height", 360) };
        root := Json.get(it, "root");

        if root {
            entry.root, error = node_from_json(dock, root, 0);

            if error != "" break;
        }

        array_add(*loaded, entry);
    }

    if error != "" {
        for loaded free_tree(it.root);
        return error;
    }

    // Everything parsed: now replace what is there.
    cancel_drag(dock);

    for dock.areas {
        if it != dock.areas[0] retire_area(dock, it);
    }

    dock.areas.count = 1;

    main := dock.areas[0];

    bury_tree(dock, main.root);
    main.root = loaded[0].root;
    clear_views(main);
    touch_area(main);

    for index: 1..loaded.count - 1 {
        if index >= loaded.count break;

        entry := loaded[index];

        if !entry.root continue;

        open_area(dock, entry.root, .{ entry.x, entry.y, entry.width, entry.height });
    }

    return "";
}

// Start a rounded panel like a docked one: the colour of `surface`, `Theme.panel_radius` corners and the thin outline on
// all four sides, drawn above what the panel holds. Put the content inside and end it with `end_panel`. A pane that holds
// several panels, such as split editors, makes one of these for each, with `dock_surface(.., .NONE)` on the pane itself.
//
// - surface: which colour.
// - style: layout and the rest of the node's look; the colour, corners and outline are the panel's.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// mount(*ui, *ui, (ui: *UI_State) {
//     begin_panel(.EDITOR, .{ grow = 1 });
//     label("inside");
//     end_panel();
// });
// frame(*ui);
// inside := find_label(*ui, "inside");
// assert(inside.parent.style.border > 0 && inside.parent.style.radius == default_theme().panel_radius);
// ```
begin_panel :: (surface: Dock_Surface = .PANEL, style: Node_Style = .{}) -> *Node {
    s := style;
    s.clip = true;

    node := begin_container(.VERTICAL, .GROUP, s);

    look := scoped_new(Panel_Look);
    look.surface = surface;

    bind(node, look, (look: *Panel_Look, node: *Node) {
        node.style = surface_style(node.style, look.surface, true);
        set_style(node, node.style);
    });

    return node;
}

// End the panel `begin_panel` started.
end_panel :: () {
    end_container(context.ui);
}

#scope_module

DRAG_THRESHOLD :: 5.0; // points the pointer travels before a press on a tab is a drag
MIN_PANE :: 60.0;
CENTER_MIN :: 200.0; // the smallest the central pane gets before the side panes shrink
GHOST_SIZE :: Vec2.{ 260, 150 }; // the window that shows where a pane dropped outside every window opens
PREVIEW_ALPHA :: 0.14; // the fill of the drop preview, over the accent
MAX_NESTING :: 64;

// A registered pane.
Dock_Pane :: struct {
    id: string; // owned
    title: string; // owned
    app: *void;
    build: (data: *void);
    mark: bool; // scratch for `dock_load`
    central: bool; // the pane that takes the space a window gains; see `dock_central`
    headerless: bool; // alone in its group it shows no tab header; see `dock_hide_header`
    surface: Dock_Surface; // the panel colour of a group whose selected pane this is; see `dock_surface`
}

// One node of a window's layout: a split of two nodes, or a group of tabs.
Dock_Node :: struct {
    parent: *Dock_Node;
    is_split: bool;
    horizontal: bool; // a split: the nodes are side by side
    ratio: float; // a split not yet sized: the first node's share
    size: float; // a split: the fixed side's size in points, kept when the split grows or shrinks (0: not yet sized)
    estimated: bool; // a split: `size` came from a guess of the room, until the dock is laid out
    position: *Signal(float); // a split: holds `size` for its widgets, while built
    flex_first: bool; // a split: the first node takes what the second does not (otherwise the second does)
    container: *Node; // a split: its widget, while built
    first: *Dock_Node;
    second: *Dock_Node;
    panes: [..] *Dock_Pane; // a group
    active: int; // a group: the selected tab
    version: *Signal(int); // a group: set to rebuild its widgets
}

// What the dock knows of a group's widgets in the window now: where to drop on it.
Group_View :: struct {
    group: *Dock_Node;
    node: *Node; // the whole group
    header: *Node; // its tab bar
    panel: *Node; // the rounded panel; with panels on and a header, the header floats above it
    tabs: [..] *Node;
}

// The layout of one window.
Dock_Area :: struct {
    dock: *Dock;
    window: Window_Id;
    root: *Dock_Node;
    version: *Signal(int); // set to build the area's panes again
    overlay: *Node;
    groups: [..] Group_View;
    estimated: bool; // a split was sized from a guess of the room; see `settle_area`
}

Dock_Drag :: struct {
    pane: *Dock_Pane;
    pressed: bool;
    active: bool;
    tab: *Tab_Ref; // the pressed tab; the drag ends with its widgets
    press: Vec2; // where the press was, on the screen
    target_area: *Dock_Area;
    target: *Dock_Node;
    zone: Dock_Zone;
    index: int;
    preview: UI_Rect; // in the target window
    point: Vec2; // the pointer, on the screen
    pointer_area: *Dock_Area; // the area whose window the pointer is over, which draws the tab's ghost
    ghost: Window_Id; // while the pointer is outside every window: a small window where the pane would open
}

Loaded_Area :: struct {
    root: *Dock_Node;
    x: float;
    y: float;
    width: float;
    height: float;
}

Tab_Ref :: struct {
    dock: *Dock;
    pane: *Dock_Pane;
}

Group_Data :: struct {
    dock: *Dock;
    area: *Dock_Area;
    group: *Dock_Node;
    node: *Node;
}

Built_Overlay :: struct {
    dock: *Dock;
    area: *Dock_Area;
    node: *Node;
}

Area_Data :: struct {
    area: *Dock_Area;
    content: *Node;
    host: *Node;
}

Dock_Divider :: struct {
    node: *Dock_Node;
    split: *Node;
    position: *Signal(float);
}

Split_Data :: struct {
    position: *Signal(float);
    horizontal: bool;
}

// ---- split sizes ----
//
// A split keeps the size of one side, the fixed side, in points; the other side, the flexible one,
// takes the rest. The flexible side is the one with the central pane, else the larger one. When the
// window grows or shrinks the flexible side absorbs the change. Once it is at its smallest, the
// fixed sides of the splits around it shrink together, each by the same share of what it can give
// up, down to its own smallest.

fixed_side :: (node: *Dock_Node) -> *Dock_Node {
    return ifx node.flex_first then node.second else node.first;
}

flex_side :: (node: *Dock_Node) -> *Dock_Node {
    return ifx node.flex_first then node.first else node.second;
}

has_central :: (node: *Dock_Node) -> bool {
    if !node return false;
    if node.is_split return has_central(node.first) || has_central(node.second);

    for node.panes if it.central return true;

    return false;
}

// The smallest `node` goes along an axis.
min_extent :: (node: *Dock_Node, horizontal: bool, bar: float) -> float {
    if !node.is_split return ifx has_central(node) then CENTER_MIN else MIN_PANE;

    first := min_extent(node.first, horizontal, bar);
    second := min_extent(node.second, horizontal, bar);

    return ifx node.horizontal == horizontal then first + bar + second else max(first, second);
}

// How much the fixed sides along the flexible spine of `node` can give up before they reach their smallest.
give_of :: (node: *Dock_Node, horizontal: bool, bar: float) -> float {
    if !node.is_split return 0;

    if node.horizontal != horizontal return max(give_of(node.first, horizontal, bar), give_of(node.second, horizontal, bar));

    return max(node.size - min_extent(fixed_side(node), horizontal, bar), 0) + give_of(flex_side(node), horizontal, bar);
}

// Choose the flexible side and the fixed size of a split that has none, from the room it has.
seed_split :: (node: *Dock_Node, extent: float, bar: float) {
    if node.size > 0 return;

    first_central := has_central(node.first);

    node.flex_first = ifx first_central != has_central(node.second) then first_central else node.ratio > 0.5;

    share := ifx node.flex_first then 1 - node.ratio else node.ratio;

    node.size = max(share * max(extent - bar, 0), 1);
    node.estimated = true;
}

// The room of the first and second side of a split `extent` long, with the fixed side held to what it can be.
split_extents :: (node: *Dock_Node, extent: float, bar: float) -> float, float {
    horizontal := node.horizontal;
    fixed := clamp(node.size, min_extent(fixed_side(node), horizontal, bar), max(extent - bar - min_extent(flex_side(node), horizontal, bar), MIN_PANE));
    first := ifx node.flex_first then extent - bar - fixed else fixed;

    return first, extent - bar - first;
}

// After layout: size the splits that were sized from a guess of the room from the dock's own rectangle.
settle_area :: (erased: *void) {
    data := cast(*Area_Data) erased;
    area := data.area;
    room := data.content.rect;

    // The panels' margin is not room for the splits.
    if area.dock.panels {
        margin := theme().panel_gap;

        room.w -= 2 * margin;
        room.h -= 2 * margin;
    }

    if !area.estimated || !area.root || room.w <= 0 || room.h <= 0 return;

    area.estimated = false;
    settle_node(area.root, room.w, room.h, theme().divider_size);
}

settle_node :: (node: *Dock_Node, width: float, height: float, bar: float) {
    if !node.is_split return;

    extent := ifx node.horizontal then width else height;

    if node.estimated {
        share := ifx node.flex_first then 1 - node.ratio else node.ratio;

        node.size = max(share * max(extent - bar, 0), 1);
        node.estimated = false;

        if node.position set(node.position, node.size);
    }

    first, second := split_extents(node, extent, bar);

    settle_node(node.first, ifx node.horizontal then first else width, ifx node.horizontal then height else first, bar);
    settle_node(node.second, ifx node.horizontal then second else width, ifx node.horizontal then height else second, bar);

    set_split_fields(node, bar);
}

// Tell the layout what a split's sides are, so it keeps the fixed side's size as the window changes.
set_split_fields :: (node: *Dock_Node, bar: float) {
    container := node.container;

    if !container return;

    container.split_second_fixed = node.flex_first;
    container.split_min = min_extent(fixed_side(node), node.horizontal, bar);
    container.split_floor = min_extent(flex_side(node), node.horizontal, bar);
    container.split_give = give_of(flex_side(node), node.horizontal, bar);

    mark_arrange(container);
}

// ---- model ----

find_pane :: (dock: *Dock, id: string) -> *Dock_Pane {
    for dock.panes if it.id == id return it;

    return null;
}

find_group :: (node: *Dock_Node, pane: *Dock_Pane) -> *Dock_Node {
    if !node return null;

    if node.is_split {
        found := find_group(node.first, pane);

        if found return found;

        return find_group(node.second, pane);
    }

    for node.panes if it == pane return node;

    return null;
}

// The group a pane is in, or null when it is closed.
locate :: (dock: *Dock, pane: *Dock_Pane) -> *Dock_Node {
    for dock.areas {
        found := find_group(it.root, pane);

        if found return found;
    }

    return null;
}

area_of :: (dock: *Dock, node: *Dock_Node) -> *Dock_Area {
    top := node;

    while top.parent top = top.parent;

    for dock.areas if it.root == top return it;

    return null;
}

area_for_window :: (dock: *Dock, window: Window_Id) -> *Dock_Area {
    for dock.areas if it.window == window return it;

    return null;
}

new_group :: () -> *Dock_Node {
    return New(Dock_Node);
}

first_group :: (node: *Dock_Node) -> *Dock_Node {
    current := node;

    while current && current.is_split current = current.first;

    return current;
}

touch :: (signal: *Signal(int)) {
    if signal set(signal, peek(signal) + 1);
}

touch_group :: (group: *Dock_Node) {
    touch(group.version);
}

touch_area :: (area: *Dock_Area) {
    touch(area.version);
}

touch_pane :: (dock: *Dock, pane: *Dock_Pane) {
    group := locate(dock, pane);

    if group touch_group(group);
}

// A new pane goes last in the first group of the main window.
append_to_main :: (dock: *Dock, pane: *Dock_Pane) {
    main := dock.areas[0];

    if !main.root {
        main.root = new_group();
        array_add(*main.root.panes, pane);
        touch_area(main);
        return;
    }

    group := first_group(main.root);

    array_add(*group.panes, pane);
    group.active = group.panes.count - 1;
    touch_group(group);
}

// Take a pane out of its group. Returns whether the tree changed shape: its group went away.
take_pane :: (dock: *Dock, pane: *Dock_Pane) -> bool {
    if dock.drag.pane == pane cancel_drag(dock);

    group := locate(dock, pane);

    if !group return false;

    index := -1;

    for group.panes if it == pane index = it_index;

    array_ordered_remove_by_index(*group.panes, index);

    if index < group.active group.active -= 1;

    group.active = clamp(group.active, 0, max(group.panes.count - 1, 0));

    if group.panes.count > 0 return false;

    area := area_of(dock, group);

    remove_view(area, group);
    unlink_group(area, group);

    return true;
}

// Cut an empty group out of its tree: its sibling takes the place of their split.
unlink_group :: (area: *Dock_Area, group: *Dock_Node) {
    if area.dock.drag.target == group cancel_drag(area.dock);

    split := group.parent;

    if !split {
        area.root = null;
    } else {
        sibling := ifx split.first == group then split.second else split.first;
        outer := split.parent;

        sibling.parent = outer;

        if !outer area.root = sibling;
        else if outer.first == split outer.first = sibling;
        else outer.second = sibling;

        bury_node(area.dock, split);
    }

    bury_node(area.dock, group);
}

// After `take_pane`: show the change, and close a window that is left empty.
refresh_after_take :: (dock: *Dock, area: *Dock_Area, group: *Dock_Node, structural: bool) {
    if !structural {
        touch_group(group);
        return;
    }

    if !area.root && area != dock.areas[0] {
        retire_area(dock, area);
        array_ordered_remove_by_value(*dock.areas, area);
        return;
    }

    touch_area(area);
}

move_pane :: (dock: *Dock, pane: *Dock_Pane, target: *Dock_Node, zone: Dock_Zone, index: int) {
    source := locate(dock, pane);

    if !source return;

    if source == target {
        if zone == .CENTER {
            from := -1;

            for source.panes if it == pane from = it_index;

            to := ifx index < 0 then source.panes.count else min(index, source.panes.count);

            if to > from to -= 1;

            array_ordered_remove_by_index(*source.panes, from);
            array_insert_at(*source.panes, pane, to);
            source.active = to;
            touch_group(source);

            return;
        }

        if source.panes.count == 1 return;
    }

    source_area := area_of(dock, source);
    target_area := area_of(dock, target);
    structural := take_pane(dock, pane);

    if zone == .CENTER {
        at := ifx index < 0 then target.panes.count else min(index, target.panes.count);

        array_insert_at(*target.panes, pane, at);
        target.active = at;
    } else {
        split_group(target_area, target, pane, zone);
        structural = true;
    }

    if structural {
        // The emptied area is looked at after the target gets its change, since both can be one.
        if !source_area.root && source_area != dock.areas[0] {
            retire_area(dock, source_area);
            array_ordered_remove_by_value(*dock.areas, source_area);
        } else {
            touch_area(source_area);
        }

        touch_area(target_area);
    } else {
        touch_group(source);
        touch_group(target);
    }
}

// Put a pane in a group of its own beside `target`.
split_group :: (area: *Dock_Area, target: *Dock_Node, pane: *Dock_Pane, zone: Dock_Zone) {
    fresh := new_group();

    array_add(*fresh.panes, pane);

    split := New(Dock_Node);
    split.is_split = true;
    split.horizontal = zone == .LEFT || zone == .RIGHT;
    split.ratio = 0.5;

    outer := target.parent;

    split.parent = outer;

    if !outer area.root = split;
    else if outer.first == target outer.first = split;
    else outer.second = split;

    if zone == .LEFT || zone == .TOP {
        split.first = fresh;
        split.second = target;
    } else {
        split.first = target;
        split.second = fresh;
    }

    fresh.parent = split;
    target.parent = split;
}

detach_pane :: (dock: *Dock, pane: *Dock_Pane, x: float, y: float) -> Window_Id {
    group := locate(dock, pane);
    area := ifx group then area_of(dock, group) else null;

    if group && area != dock.areas[0] && !area.root.is_split && group.panes.count == 1 return area.window;

    size := Vec2.{ 480, 360 };
    view := ifx area then find_view(area, group) else null;

    if view && view.node.rect.w > 0 size = .{ view.node.rect.w, view.node.rect.h };

    if group {
        structural := take_pane(dock, pane);
        refresh_after_take(dock, area, group, structural);
    }

    fresh := new_group();

    array_add(*fresh.panes, pane);

    return open_area(dock, fresh, .{ x, y, size.x, size.y });
}

// Open a window for a layout. The window keeps the dock's idea of what it holds in `area`.
open_area :: (dock: *Dock, root: *Dock_Node, rect: UI_Rect) -> Window_Id {
    area := New(Dock_Area);
    area.dock = dock;
    area.root = root;

    options: Window_Options;
    options.title = ifx root.is_split then "Panels" else root.panes[0].title;
    options.width = cast(int) rect.w;
    options.height = cast(int) rect.h;
    options.x = cast(int) rect.x;
    options.y = cast(int) rect.y;
    options.positioned = true;
    options.on_close = close_handler(area, (area: *Dock_Area, ui: *UI_State, window: Window_Id) -> bool {
        redock_area(area.dock, area);
        return true;
    });

    array_add(*dock.areas, area);

    area.window = open_window(dock.ui, options, area, (area: *Dock_Area) {
        build_area(area);
    });

    if area.window == .{} {
        // The window could not be made: put the panes back.
        array_ordered_remove_by_value(*dock.areas, area);
        redock_area(dock, area);
    }

    return area.window;
}

// The user closed a window of the dock: its panes go back to the main window.
redock_area :: (dock: *Dock, area: *Dock_Area) {
    cancel_drag_over(dock, area);

    panes: [..] *Dock_Pane;

    defer array_free(panes);

    collect_panes(area.root, *panes);
    bury_tree(dock, area.root);
    area.root = null;

    array_ordered_remove_by_value(*dock.areas, area);
    array_add(*dock.dead, area);

    for panes append_to_main(dock, it);
}

// A window that is going away: its area waits to be freed until nothing can touch it.
retire_area :: (dock: *Dock, area: *Dock_Area) {
    cancel_drag_over(dock, area);
    bury_tree(dock, area.root);
    area.root = null;
    clear_views(area);

    close(dock.ui, area.window);
    array_add(*dock.dead, area);
}

// Free what earlier changes took out. An effect waiting to run may still read it, as when a handler changes the dock
// twice before anything is shown, and then it waits for a later change.
reap_dead :: (dock: *Dock) {
    r := reactive_of(dock.ui);

    if r.flushing || r.queue.count return;

    for dock.dead free_area(it);
    for dock.dead_nodes free_node(it);

    dock.dead.count = 0;
    dock.dead_nodes.count = 0;
}

// A node no longer in any tree. Effects that still hold it find no panes there.
bury_node :: (dock: *Dock, node: *Dock_Node) {
    node.panes.count = 0;
    array_add(*dock.dead_nodes, node);
}

bury_tree :: (dock: *Dock, node: *Dock_Node) {
    if !node return;

    bury_tree(dock, node.first);
    bury_tree(dock, node.second);
    bury_node(dock, node);
}

collect_panes :: (node: *Dock_Node, into: *[..] *Dock_Pane) {
    if !node return;

    if node.is_split {
        collect_panes(node.first, into);
        collect_panes(node.second, into);
    } else {
        for node.panes array_add(into, it);
    }
}

free_node :: (node: *Dock_Node) {
    array_free(node.panes);
    free(node);
}

free_tree :: (node: *Dock_Node) {
    if !node return;

    free_tree(node.first);
    free_tree(node.second);
    free_node(node);
}

free_area :: (area: *Dock_Area) {
    free_tree(area.root);
    clear_views(area);
    array_free(area.groups);
    free(area);
}

free_dock :: (dock: *Dock) {
    for dock.areas free_area(it);
    for dock.dead free_area(it);
    for dock.dead_nodes free_node(it);

    for dock.panes {
        free(it.id.data);
        free(it.title.data);
        free(it);
    }

    array_free(dock.areas);
    array_free(dock.dead);
    array_free(dock.dead_nodes);
    array_free(dock.panes);
    free(dock);
}

// ---- views ----

find_view :: (area: *Dock_Area, group: *Dock_Node) -> *Group_View {
    for *area.groups if it.group == group return it;

    return null;
}

remove_view :: (area: *Dock_Area, group: *Dock_Node) {
    for area.groups {
        if it.group != group continue;

        array_free(it.tabs);
        array_unordered_remove_by_index(*area.groups, it_index);
        return;
    }
}

clear_views :: (area: *Dock_Area) {
    for area.groups array_free(it.tabs);

    area.groups.count = 0;
}

build_area :: (area: *Dock_Area) -> *Node {
    host := begin_container(.STACK, .GROUP, .{ grow = 1, clip = true });

    defer end_container(context.ui);

    data := scoped_new(Area_Data);
    data.area = area;
    data.host = host;
    data.content = begin_container(.VERTICAL, .GROUP, .{ grow = 1, padding = ifx area.dock.panels then theme().panel_gap else 0 });
    end_container(context.ui);

    array_add(*context.ui.layout_hooks, Handler.{ settle_area, data });

    on_cleanup(data, (data: *Area_Data) {
        hooks := *data.host.ui.layout_hooks;

        for hooks.* if it.data == data {
            array_unordered_remove_by_index(hooks, it_index);
            break;
        }
    });

    area.version = signal(0);

    overlay := widget(.LEAF, .GROUP, .{});
    overlay.paint = dock_overlay_paint;
    overlay.paint_data = area;
    overlay.paint_size = .{ 1, 1 };
    area.overlay = overlay;

    // Cleanups run newest first: the area lets go of the overlay before the node is freed. A closed
    // area may already be gone, so it is looked for among the dock's.
    built := scoped_new(Built_Overlay);
    built.dock = area.dock;
    built.area = area;
    built.node = overlay;

    on_cleanup(built, (built: *Built_Overlay) {
        for built.dock.areas if it == built.area && it.overlay == built.node it.overlay = null;
    });

    effect(data, (data: *Area_Data) {
        area := data.area;

        get(area.version);
        clear_views(area);

        if area.root build_in(data.content, data, (erased: *void) {
            data := cast(*Area_Data) erased;
            // The room the dock had when last laid out; before the first layout, the window's.
            room := ifx data.content.rect.w > 0 then Vec2.{ data.content.rect.w, data.content.rect.h } else context.ui.size;

            build_node(data.area, data.area.root, room);
        });
    });

    return host;
}

build_node :: (area: *Dock_Area, node: *Dock_Node, size: Vec2) {
    if node.is_split build_split(area, node, size);
    else build_group(area, node);
}

build_split :: (area: *Dock_Area, node: *Dock_Node, size: Vec2) {
    horizontal := node.horizontal;
    bar := theme().divider_size;
    extent := ifx horizontal then size.x else size.y;

    if node.size <= 0 || node.estimated area.estimated = true;

    seed_split(node, extent, bar);

    first_extent, second_extent := split_extents(node, extent, bar);

    container := begin_container(ifx horizontal then Layout_Axis.HORIZONTAL else .VERTICAL, .SPLIT, .{ grow = 1 });

    defer end_container(context.ui);

    node.container = container;

    split := scoped_new(Split_Data);
    split.position = signal(node.size);
    node.position = split.position;
    split.horizontal = horizontal;

    first_size := ifx horizontal then Vec2.{ first_extent, size.y } else .{ size.x, first_extent };
    second_size := ifx horizontal then Vec2.{ second_extent, size.y } else .{ size.x, second_extent };

    first_grow: float = ifx node.flex_first then 1 else 0;

    first_pane := begin_container(.VERTICAL, .GROUP, .{ grow = first_grow, clip = true });

    if !node.flex_first bind(first_pane, split, fix_pane_size);

    build_node(area, node.first, first_size);
    end_container(context.ui);

    bar_node := widget(.LEAF, .SEPARATOR, .{});
    bar_node.pointer = true;
    bar_node.animated = true;
    bar_node.cursor = ifx horizontal then Cursor_Kind.RESIZE_HORIZONTAL else Cursor_Kind.RESIZE_VERTICAL;
    bar_node.paint = divider_paint;
    bar_node.measure = (ui: *UI_State, node: *Node) -> Vec2 {
        size := theme().divider_size;
        return ifx node.parent.axis == .HORIZONTAL then Vec2.{ size, 0 } else Vec2.{ 0, size };
    };

    drag := scoped_new(Dock_Divider);
    drag.node = node;
    drag.split = container;
    drag.position = split.position;
    bar_node.on_input = .{ dock_divider_input, drag };

    second_pane := begin_container(.VERTICAL, .GROUP, .{ grow = 1 - first_grow, clip = true });

    if node.flex_first bind(second_pane, split, fix_pane_size);

    build_node(area, node.second, second_size);
    end_container(context.ui);

    set_split_fields(node, bar);
}

// Holds a split's fixed pane at the size the split keeps; the layout shares out what the window has.
fix_pane_size :: (split: *Split_Data, pane: *Node) {
    style := pane.style;

    if split.horizontal style.width = get(split.position);
    else style.height = get(split.position);

    set_style(pane, style);
}

dock_divider_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    drag := cast(*Dock_Divider) data;

    if event.kind != .MOUSE_MOVE && event.kind != .MOUSE_DOWN return;

    split := drag.node;
    horizontal := split.horizontal;
    bar := root_ui(ui).theme_value.divider_size;
    pointer := ifx horizontal then ui.input.mouse_x else ui.input.mouse_y;
    origin := ifx horizontal then drag.split.rect.x else drag.split.rect.y;
    extent := ifx horizontal then drag.split.rect.w else drag.split.rect.h;

    first := pointer - origin - floor(bar / 2);
    wanted := ifx split.flex_first then extent - bar - first else first;
    low := min_extent(fixed_side(split), horizontal, bar);
    high := max(extent - bar - min_extent(flex_side(split), horizontal, bar), low);

    split.size = clamp(wanted, low, high);
    split.estimated = false;
    set(drag.position, split.size);

    // The splits around this one share out their own sizes by what is left to give.
    outer := split.parent;

    for 1..MAX_NESTING {
        if !outer break;

        set_split_fields(outer, bar);
        outer = outer.parent;
    }
}

build_group :: (area: *Dock_Area, group: *Dock_Node) {
    node := begin_container(.VERTICAL, .GROUP, .{ grow = 1, clip = true });

    defer end_container(context.ui);

    data := scoped_new(Group_Data);
    data.dock = area.dock;
    data.area = area;
    data.group = group;
    data.node = node;

    group.version = signal(0);

    // A group with a tab header floats the header on the window and makes the pane's body the panel; one without
    // is a panel as a whole.
    if area.dock.panels {
        bind(node, data, (data: *Group_Data, node: *Node) {
            get(data.group.version);

            if !data.group.panes.count return;

            node.style = panel_style(node.style, data.group, !floats_header(data.group));
            set_style(node, node.style);
        });
    }

    effect(data, (data: *Group_Data) {
        get(data.group.version);

        if !data.group.panes.count return; // taken out; the area is about to be built again

        view := find_view(data.area, data.group);

        if !view {
            array_add(*data.area.groups, .{ group = data.group, node = data.node });
            view = find_view(data.area, data.group);
        }

        array_reset(*view.tabs);

        build_in(data.node, data, (erased: *void) {
            build_group_body(cast(*Group_Data) erased);
        });
    });
}

// Whether a group in a dock with panels shows its tab bar above its panel, not inside it.
floats_header :: (group: *Dock_Node) -> bool {
    return !(group.panes.count == 1 && group.panes[0].headerless);
}

Panel_Look :: struct {
    surface: Dock_Surface;
}

// `style` with the look of a docked panel (the pane's surface, the rounded corners and the thin outline), or with none of it.
panel_style :: (style: Node_Style, group: *Dock_Node, on: bool) -> Node_Style {
    pane := group.panes[min(group.active, group.panes.count - 1)];

    return surface_style(style, pane.surface, on);
}

// `style` as a panel of `surface`: its colour, the corners of `Theme.panel_radius` and the thin outline on all four sides.
// With `on` false, or with `.NONE`, it has none of that.
surface_style :: (style: Node_Style, surface: Dock_Surface, on: bool) -> Node_Style {
    t := theme();
    result := style;

    result.background = .{};
    result.radius = 0;
    result.border = 0;

    if !on return result;

    if #complete surface == {
        case .PANEL; result.background = t.panel;
        case .SIDEBAR; result.background = t.sidebar;
        case .EDITOR; result.background = t.editor_surface;
        case .NONE; return result;
    }

    result.radius = t.panel_radius;
    result.border = 1 / max(context.ui.text.scale, 1);
    result.border_color = t.panel_outline;

    return result;
}

// The tab bar of a group: a tab for each pane and the button that pops the selected one out.
build_group_header :: (data: *Group_Data, group: *Dock_Node, view: *Group_View) {
    bar := make_tab_bar(.{}, data.dock.panels);

    view.header = bar.node;

    for pane, index: group.panes {
        ref := scoped_new(Tab_Ref);
        ref.dock = data.dock;
        ref.pane = pane;

        // A freed tab gets no release, so its drag ends here.
        on_cleanup(ref, (ref: *Tab_Ref) {
            if ref.dock.drag.tab == ref cancel_drag(ref.dock);
        });

        tab_node := tab(pane.title, index == group.active, .{
            closable = true,
            on_select = handler(ref, (ref: *Tab_Ref) {
                dock_select(ref.dock, ref.pane.id);
            }),
            on_close = handler(ref, (ref: *Tab_Ref) {
                dock_close_pane(ref.dock, ref.pane.id);
            }),
        });

        tab_node.on_input = .{ tab_input, ref };
        tab_node.on_double_click = handler(ref, (ref: *Tab_Ref) {
            ui := context.ui;
            point := screen_point(ui, ui.input.mouse_x, ui.input.mouse_y);

            corner := detach_corner(ref.dock, point);
            detach_pane(ref.dock, ref.pane, corner.x, corner.y);
        });

        array_add(*view.tabs, tab_node);
    }

    spacer();

    out := scoped_new(Tab_Ref);
    out.dock = data.dock;
    out.pane = group.panes[group.active];

    pop := button("", .{ variant = .SUBTLE, icon = .EXTERNAL_LINK, tooltip = "Pop out", on_click = handler(out, (ref: *Tab_Ref) {
        group := locate(ref.dock, ref.pane);

        if !group return;

        area := area_of(ref.dock, group);
        view := find_view(area, group);
        corner := screen_point(window_ui(ref.dock.ui, area.window), view.node.rect.x + 30, view.node.rect.y + 30);

        detach_pane(ref.dock, ref.pane, corner.x, corner.y);
    }) });

    set_label(pop, "Pop out");

    end_container(context.ui);
}

build_group_body :: (data: *Group_Data) {
    group := data.group;
    view := find_view(data.area, group);

    if group.panes.count == 1 && group.panes[0].headerless {
        view.header = null;
    } else {
        build_group_header(data, group, view);
    }

    body := begin_container(.VERTICAL, .GROUP, .{ grow = 1, clip = true });
    pane := group.panes[group.active];

    view.panel = body;

    if data.dock.panels && view.header {
        bind(body, data, (data: *Group_Data, body: *Node) {
            get(data.group.version);

            if !data.group.panes.count return;

            body.style = panel_style(body.style, data.group, true);
            set_style(body, body.style);
        });
    }

    pane.build(pane.app);
    end_container(context.ui);
}

// ---- dragging ----

tab_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    ref := cast(*Tab_Ref) data;
    dock := ref.dock;
    drag := *dock.drag;

    if event.kind == {
        case .MOUSE_DOWN;
            cancel_drag(dock);
            drag.tab = ref;
            drag.pane = ref.pane;
            drag.pressed = true;
            drag.press = screen_point(ui, ui.input.mouse_x, ui.input.mouse_y);
        case .MOUSE_MOVE;
            if !drag.pressed || drag.pane != ref.pane return;

            point := screen_point(ui, ui.input.mouse_x, ui.input.mouse_y);

            if !drag.active {
                moved := abs(point.x - drag.press.x) + abs(point.y - drag.press.y);

                if moved < DRAG_THRESHOLD return;

                drag.active = true;
            }

            aim(dock, point);
        case .MOUSE_UP;
            if !drag.pressed || drag.pane != ref.pane return;

            point := screen_point(ui, ui.input.mouse_x, ui.input.mouse_y);

            finish_drag(dock, point);
        case; // a tab only reacts to the mouse buttons and moves
    }
}

// Find the group and zone under a screen point, and show the drop preview there: a ghost of the
// tab follows the pointer, and outside every window a small window shows where the pane would open.
aim :: (dock: *Dock, point: Vec2) {
    drag := *dock.drag;
    before := drag.target_area;
    before_pointer := drag.pointer_area;

    drag.point = point;
    drag.target_area = null;
    drag.target = null;
    drag.pointer_area = null;

    window := window_under(dock, point);
    area := ifx window != .{} then area_for_window(dock, window) else null;

    if area {
        drag.pointer_area = area;
        x, y := window_point(dock, window, point);

        for area.groups {
            if !it.node || !contains(it.node.rect, x, y) continue;

            drag.target_area = area;
            drag.target = it.group;
            drag.zone, drag.index, drag.preview = zone_at(it, x, y);
            break;
        }
    }

    if before && before != drag.target_area invalidate_overlay(before);
    if before_pointer && before_pointer != drag.pointer_area invalidate_overlay(before_pointer);
    if drag.target_area invalidate_overlay(drag.target_area);
    if drag.pointer_area invalidate_overlay(drag.pointer_area);

    if window == .{} show_ghost(dock, point);
    else hide_ghost(dock);
}

// A screen point in the UI points of a window, the reverse of `screen_point`.
window_point :: (dock: *Dock, window: Window_Id, point: Vec2) -> float, float {
    origin := window_rect(dock.ui, window);
    zoom := ui_zoom(dock.ui);

    return (point.x - origin.x) / zoom, (point.y - origin.y) / zoom;
}

// The window under a screen point, leaving out the drag's ghost window.
window_under :: (dock: *Dock, point: Vec2) -> Window_Id {
    ids := window_ids(dock.ui);

    for < ids {
        if it == dock.drag.ghost continue;
        rect := window_rect(dock.ui, it);
        x, y := window_point(dock, it, point);

        if contains(.{ 0, 0, rect.w, rect.h }, x, y) return it;
    }

    return .{};
}

// Where a pane dropped at a screen point opens its window: the pointer rests on its tab.
detach_corner :: (dock: *Dock, point: Vec2) -> Vec2 {
    zoom := ui_zoom(dock.ui);

    return .{ point.x - 40 * zoom, point.y - 12 * zoom };
}

// Open the ghost window, or move it to follow the pointer.
show_ghost :: (dock: *Dock, point: Vec2) {
    drag := *dock.drag;
    corner := detach_corner(dock, point);
    rect := UI_Rect.{ corner.x, corner.y, GHOST_SIZE.x, GHOST_SIZE.y };

    if drag.ghost != .{} && window_ui(dock.ui, drag.ghost) {
        place_window(dock.ui, drag.ghost, rect);
        return;
    }

    options: Window_Options;
    options.title = drag.pane.title;
    options.width = cast(int) rect.w;
    options.height = cast(int) rect.h;
    options.x = cast(int) rect.x;
    options.y = cast(int) rect.y;
    options.positioned = true;

    drag.ghost = open_window(dock.ui, options, drag.pane, build_ghost);
}

hide_ghost :: (dock: *Dock) {
    if dock.drag.ghost == .{} return;

    close(dock.ui, dock.drag.ghost);
    dock.drag.ghost = .{};
}

// The ghost window: a tab bar with the pane's tab, and a line saying what a release does.
build_ghost :: (pane: *Dock_Pane) {
    for column(.{ grow = 1 }) {
        for tab_bar() tab(pane.title, true);

        for column(.{ grow = 1, align = .CENTER, justify = .CENTER, gap = 6 }) {
            icon(.EXTERNAL_LINK, .{ size = 18, muted = true });
            label("Release to open in a new window", .{ muted = true, size = 12 });
        }
    }
}

invalidate_overlay :: (area: *Dock_Area) {
    if area.overlay invalidate_paint(area.overlay);
}

// The zone of a group at a point in its window, the tab index for the center, and the highlight.
zone_at :: (view: Group_View, x: float, y: float) -> Dock_Zone, int, UI_Rect {
    r := view.node.rect;

    if view.header && contains(view.header.rect, x, y) {
        index := 0;

        for view.tabs if x > it.rect.x + it.rect.w / 2 index = it_index + 1;

        return .CENTER, index, r;
    }

    zone, taken := drop_zone_in(r, x, y);

    return zone, -1, taken;
}

// Forget the drag: close its ghost window and take its preview off the screen.
cancel_drag :: (dock: *Dock) {
    hide_ghost(dock);

    drag := dock.drag;

    dock.drag = .{};

    if drag.target_area invalidate_overlay(drag.target_area);
    if drag.pointer_area invalidate_overlay(drag.pointer_area);
}

// Cancel a drag that is over an area that is going away.
cancel_drag_over :: (dock: *Dock, area: *Dock_Area) {
    if dock.drag.target_area == area || dock.drag.pointer_area == area cancel_drag(dock);
}

finish_drag :: (dock: *Dock, point: Vec2) {
    drag := dock.drag;

    cancel_drag(dock);

    if !drag.active return;

    if drag.target {
        move_pane(dock, drag.pane, drag.target, drag.zone, drag.index);
    } else if window_under(dock, point) == .{} {
        corner := detach_corner(dock, point);
        detach_pane(dock, drag.pane, corner.x, corner.y);
    }
}

// The drop preview, a soft translucent card over where the pane would go, and the ghost of the
// dragged tab under the pointer.
dock_overlay_paint :: (ui: *UI_State, node: *Node) {
    area := cast(*Dock_Area) node.paint_data;
    drag := *area.dock.drag;

    if !drag.active return;

    t := theme();

    if drag.target_area == area {
        r := inset(drag.preview, 3);
        draw_rect(ui, r, with_alpha(t.accent, PREVIEW_ALPHA), t.radius_large, 1.5, with_alpha(t.accent, 0.5));
    }

    if drag.pointer_area == area {
        x, y := window_point(area.dock, area.window, drag.point);
        style := Text_Style.{ size = t.font_size, color = t.text };
        width := shaped_width(*ui.text, drag.pane.title, style);
        height := font_metrics(*ui.text, .SANS, t.font_size).line_height;
        pill := UI_Rect.{ x + 12, y + 10, width + 2 * t.padding, height + 2 * t.tab_padding };

        draw_shadow(ui, pill, t.radius_small + 1, 10, t.shadow, 0, 3);
        draw_rect(ui, pill, with_alpha(t.surface_overlay, 0.92), t.radius_small + 1, 1, t.outline);
        draw_text(ui, pill.x + t.padding, pill.y + t.tab_padding, drag.pane.title, style);
    }
}

// ---- layout files ----

node_to_json :: (node: *Dock_Node) -> Json.Json_Value {
    value := Json.json_object();

    if node.is_split {
        Json.set(*value, "axis", Json.json_string(ifx node.horizontal then "horizontal" else "vertical"));

        if node.size > 0 && !node.estimated {
            Json.set(*value, "flex", Json.json_string(ifx node.flex_first then "first" else "second"));
            Json.set(*value, "size", Json.json_float(cast(float64) node.size));
        } else {
            Json.set(*value, "ratio", Json.json_float(cast(float64) node.ratio));
        }

        Json.set(*value, "first", node_to_json(node.first));
        Json.set(*value, "second", node_to_json(node.second));

        return value;
    }

    names := Json.json_array();

    for node.panes Json.push(*names, Json.json_string(it.id));

    Json.set(*value, "tabs", names);
    Json.set(*value, "active", Json.json_int(node.active));

    return value;
}

json_number :: (value: *Json.Json_Value, key: string, fallback: float = 0) -> float {
    member := Json.get(value, key);

    if !member || member.kind != .NUMBER return fallback;

    number, ok := Json.as_float64(member);

    return ifx ok then cast(float) number else fallback;
}

// A node from JSON, or null when it holds no registered pane. The error is empty when all went well.
node_from_json :: (dock: *Dock, value: *Json.Json_Value, depth: int) -> *Dock_Node, string {
    if value.kind != .OBJECT return null, "dock layout: a node must be an object";
    if depth > MAX_NESTING return null, "dock layout: nested too deeply";

    tabs := Json.get(value, "tabs");

    if tabs {
        if tabs.kind != .ARRAY return null, "dock layout: \"tabs\" must be an array of pane ids";

        group := new_group();

        for *tabs.items {
            id, ok := Json.as_string(it);

            if !ok {
                free_tree(group);
                return null, "dock layout: \"tabs\" must be an array of pane ids";
            }

            pane := find_pane(dock, id);

            if !pane || pane.mark continue;

            pane.mark = true;
            array_add(*group.panes, pane);
        }

        if group.panes.count == 0 {
            free_node(group);
            return null, "";
        }

        group.active = clamp(cast(int) json_number(value, "active"), 0, group.panes.count - 1);

        return group, "";
    }

    axis := Json.get(value, "axis");
    first_value := Json.get(value, "first");
    second_value := Json.get(value, "second");

    if !axis || !first_value || !second_value return null, "dock layout: a node needs \"tabs\", or \"axis\", \"first\" and \"second\"";

    text, ok := Json.as_string(axis);

    if !ok || (text != "horizontal" && text != "vertical") return null, "dock layout: \"axis\" is \"horizontal\" or \"vertical\"";

    first, error := node_from_json(dock, first_value, depth + 1);

    if error != "" return null, error;

    second: *Dock_Node;
    second, error = node_from_json(dock, second_value, depth + 1);

    if error != "" {
        free_tree(first);
        return null, error;
    }

    // A side with nothing left to show gives its place to the other.
    if !first return second, "";
    if !second return first, "";

    split := New(Dock_Node);
    split.is_split = true;
    split.horizontal = text == "horizontal";
    split.ratio = clamp(json_number(value, "ratio", 0.5), 0.05, 0.95);

    flex := Json.get(value, "flex");
    size := json_number(value, "size");

    if flex && size > 0 {
        name, named := Json.as_string(flex);

        if named && (name == "first" || name == "second") {
            split.flex_first = name == "first";
            split.size = size;
        }
    }

    split.first = first;
    split.second = second;
    first.parent = split;
    second.parent = split;

    return split, "";
}
