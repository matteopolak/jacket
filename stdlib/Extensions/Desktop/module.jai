// Native menus, file dialogs and opt-in text services for desktop windows.
// @experimental

// test: skip_on(.WASM, .ANDROID, .IOS, reason = "Extensions/Desktop drives native windows on macOS, Windows and Linux only")

#assert OS == .MACOS || OS == .WINDOWS || OS == .LINUX "Extensions/Desktop drives native windows on macOS, Windows and Linux";

#import "Basic";
WT :: #import "Window_Type";
Scale :: #import "internal/window/pixel-scale";
Title :: #import "internal/window/title-bar";

// Whether an item can be chosen right now. It runs when the user opens the menu or presses the item's shortcut, so the
// answer is always current. Keep it quick and do not touch menus from it.
Enabled_Proc :: #type (action: u16) -> bool;

// A flat native menu entry. `menu` groups entries into top-level menus; `action` must be unique and nonzero. `key` is an
// uppercase ASCII letter (0: none), with Cmd on macOS or Ctrl on Windows. `shift` adds Shift. Strings are borrowed only
// during creation.
//
// - `menu` may be a path: "File/Open Recent" puts the entry in the submenu "Open Recent" of "File". A submenu sits where
//   its first entry appears. Part names cannot be empty, and cannot contain `/`.
// - `separator` makes a divider line; it takes no title, action, shortcut, check mark or predicate.
// - `checked` shows a check mark at first; `set_menu_item_checked` changes it. The menu never toggles it by itself.
// - `enabled` decides whether the entry can be chosen; null means always.
//
// ```jai
// item := Menu_Item.{ menu = "File", title = "Open…", action = 1, key = #char "O" };
// assert(item.action == 1);
// divider := Menu_Item.{ menu = "File", separator = true };
// assert(valid_menu(.[item, divider]));
// ```
Menu_Item :: struct {
    menu: string;
    title: string;
    action: u16; // nonzero; unique in the menu
    key: u8; // uppercase ASCII letter; 0 means no shortcut
    shift: bool;
    separator: bool;
    checked: bool;
    enabled: Enabled_Proc;
}

// What a menu remembers about one entry after creation.
Item_State :: struct {
    action: u16;
    checked: bool;
    enabled: Enabled_Proc;
    native: *void; // macOS: the NSMenuItem
    parent: *void; // Windows: the popup menu that holds the entry
}

// An owned menu installation, used on the window's thread. macOS allows one installation per
// application; Windows allows one per window. Remove it before destroying its window.
Native_Menu :: struct {
    window: WT.Window_Type;
    handle: *void;
    target: *void;
    accelerators: *void;
    previous: *void;
    pending: [..] u16;
    states: [..] Item_State;
}

// Checks IDs, titles, menu paths and shortcut uniqueness without contacting a window server.
valid_menu :: (items: [] Menu_Item) -> bool {
    for item, index: items {
        if !valid_path(item.menu) return false;

        if item.separator {
            if item.title.count || item.action || item.key || item.shift || item.checked || item.enabled return false;
            continue;
        }

        if !item.title.count || !item.action return false;
        if item.key != 0 && (item.key < #char "A" || item.key > #char "Z") return false;

        for earlier: 0..index - 1 {
            if items[earlier].separator continue;
            if items[earlier].action == item.action return false;
            if item.key && items[earlier].key == item.key && items[earlier].shift == item.shift return false;
        }
    }

    return true;
}

// Whether the entry at `action` shows a check mark. False for no menu or an unknown action.
is_menu_item_checked :: (menu: *Native_Menu, action: u16) -> bool {
    if !menu return false;
    for menu.states if it.action == action return it.checked;
    return false;
}

// Shows or hides the check mark of an entry. Returns false for no menu or an unknown action. Call it on the window's
// thread. Choosing an entry does not toggle its mark; the program does that when it takes the action.
set_menu_item_checked :: (menu: *Native_Menu, action: u16, checked: bool) -> bool {
    if !menu return false;

    for *menu.states if it.action == action {
        it.checked = checked;
        show_checked(menu, it);

        return true;
    }

    return false;
}

// OPEN selects an existing file; SAVE selects an output path; FOLDER selects a directory.
Dialog_Kind :: enum {
    OPEN;
    SAVE;
    FOLDER;
}

// ACCEPTED, CANCELLED, UNSUPPORTED or FAILED. Cancellation must not invoke a fallback prompt.
Dialog_Status :: enum {
    ACCEPTED;
    CANCELLED;
    UNSUPPORTED;
    FAILED;
}

// A dialog outcome with an owned UTF-8 path. Release `path` with `Basic.free` after using it.
Dialog_Result :: struct {
    status: Dialog_Status = .UNSUPPORTED;
    path: string; // owned; free even when empty
}

// Takes the next selected action ID, or zero when empty.
poll_native_menu :: (menu: *Native_Menu) -> u16 {
    if !menu || !menu.pending.count return 0;
    action := menu.pending[0];
    array_ordered_remove_by_index(*menu.pending, 0);
    return action;
}

#load "monitors.jai";

#if OS == .MACOS {
    #load "cocoa.jai";
    #load "cocoa-text.jai";
    #load "cocoa-events.jai";
    #load "cocoa-scale.jai";
    #load "cocoa-cursor.jai";
    #load "cocoa-titlebar.jai";
    #load "cocoa-monitors.jai";
} else #if OS == .WINDOWS {
    #load "windows.jai";
    #load "windows-text.jai";
    #load "windows-events.jai";
    #load "windows-cursor.jai";
    #load "windows-titlebar.jai";
    #load "windows-monitors.jai";
} else {
    #load "x11-events.jai";
    #load "x11-monitors.jai";
    #load "x11-text.jai";
    #load "x11-cursor.jai";
    #load "x11-titlebar.jai";

    // Linux has no native menu backend; returns null.
    create_native_menu :: (window: WT.Window_Type, items: [] Menu_Item, name := "") -> *Native_Menu {
        return null;
    }

    // Releases a menu; a no-op on Linux.
    destroy_native_menu :: (menu: *Native_Menu) {}

    // Shows the entry's check mark; a no-op on Linux.
    show_checked :: (menu: *Native_Menu, state: *Item_State) {}

    // Linux returns UNSUPPORTED without opening a dialog.
    native_file_dialog :: (window: WT.Window_Type, kind: Dialog_Kind, directory: string = "", name: string = "") -> Dialog_Result {
        return .{};
    }
}

#load "events.jai";

// The desktop pixel scale of a window, as a multiple of 96 DPI (2 on a Retina display, 1.25 at 120 DPI). Window sizes
// and input coordinates stay in the units the window system uses; use the scale to size fonts and UI.
//
// - Windows: the DPI of the monitor the window is on.
// - Linux: `Xft.dpi` of the root `RESOURCE_MANAGER` property, else an estimate from the screen's pixels and millimetres.
// - macOS: the backing scale factor of the window.
//
// ```jai,no_run
// #import "Window_Creation";
// window := create_window(800, 600, "scale");
// scale := get_pixel_scale(window);
// assert(scale >= 1);
// ```
get_pixel_scale :: Scale.get_pixel_scale;

#scope_module
menus: [..] *Native_Menu;

// One menu of the layout: node 0 is the menu bar, the others are menus and submenus in order of appearance.
Menu_Node :: struct {
    title: string; // borrowed from the item that named it
    parent: int; // -1 for the menu bar
    entries: [..] Menu_Entry;
}

// An entry of a node: an item (index into the items) or a submenu (index of its node). The other is -1.
Menu_Entry :: struct {
    item: int = -1;
    submenu: int = -1;
}

valid_path :: (path: string) -> bool {
    if !path.count return false;

    start := 0;

    for end: 0..path.count {
        if end < path.count && path[end] != #char "/" continue;
        if end == start return false;

        start = end + 1;
    }

    return true;
}

// Groups the items by menu path. Menus and submenus keep the order of their first item, and a menu's entries keep the
// order of the items, so a submenu sits where its first entry appears. The titles are borrowed from `items`.
layout_menu :: (items: [] Menu_Item) -> [..] Menu_Node {
    nodes: [..] Menu_Node;

    nodes.allocator = context.default_allocator;
    array_add(*nodes, .{ parent = -1 });

    for item, index: items {
        node := 0;
        start := 0;

        for end: 0..item.menu.count {
            if end < item.menu.count && item.menu[end] != #char "/" continue;

            part := string.{ end - start, item.menu.data + start };
            child := -1;

            start = end + 1;

            for entry: nodes[node].entries if entry.submenu >= 0 && nodes[entry.submenu].title == part {
                child = entry.submenu;
                break;
            }

            if child < 0 {
                array_add(*nodes, .{ title = part, parent = node });
                child = nodes.count - 1;
                add_entry(*nodes[node], .{ submenu = child });
            }

            node = child;
        }

        add_entry(*nodes[node], .{ item = index });
    }

    return nodes;
}

add_entry :: (node: *Menu_Node, entry: Menu_Entry) {
    if !node.entries.allocator.proc node.entries.allocator = context.default_allocator;
    array_add(*node.entries, entry);
}

free_layout :: (nodes: [..] Menu_Node) {
    for nodes array_free(it.entries);
    array_free(nodes);
}

// Records each entry's state; the platform code fills in the native handles as it creates them.
track_items :: (menu: *Native_Menu, items: [] Menu_Item) {
    if !menu.states.allocator.proc menu.states.allocator = context.default_allocator;

    for items if !it.separator array_add(*menu.states, .{ action = it.action, checked = it.checked, enabled = it.enabled });
}

free_states :: (menu: *Native_Menu) {
    array_free(menu.states);
    menu.states = type_of(menu.states).{};
}

// Runs the predicate of an entry; an entry without one can always be chosen.
item_enabled :: (menu: *Native_Menu, action: u16) -> bool {
    for menu.states if it.action == action {
        if !it.enabled return true;
        return it.enabled(action);
    }

    return false;
}

register_menu :: (menu: *Native_Menu) {
    if !menus.allocator.proc menus.allocator = context.default_allocator;
    array_add(*menus, menu);
}

unregister_menu :: (menu: *Native_Menu) {
    for menus if it == menu {
        remove it;
        break;
    }

    if !menus.count {
        array_free(menus);
        menus = type_of(menus).{};
    }

    array_free(menu.pending);
    free_states(menu);
    free(menu);
}

queue_action :: (menu: *Native_Menu, action: u16) {
    if !menu.pending.allocator.proc menu.pending.allocator = context.default_allocator;
    array_add(*menu.pending, action);
}
