// The overlay layer: content drawn above the whole tree and offered input first.
//
// A popup is a container placed relative to an anchor rectangle (or a point), kept inside the
// window, and built like any other widget tree. While one is open a click outside it, or Escape,
// closes it. Menus, dropdowns, tooltips and the drag ghost are popups of different kinds.
//
// Overlay nodes belong to the UI's `overlay_root`, a second root that is laid out, painted and
// hit-tested after (above) the main one. Each popup lives in a scope of its own, so closing it
// frees everything it built.

// Where a popup goes relative to its anchor rectangle. The popup flips to the other side, then
// slides, when it would leave the window.
//
// ```jai
// options := Popup_Options.{ placement = .RIGHT_OF };
// assert(options.placement == .RIGHT_OF);
// ```
Popup_Placement :: enum u8 {
    NONE; // not a popup: laid out by its parent
    BELOW; // under the anchor, left edges aligned
    AT_POINT; // with its top left at the anchor's top left (a context menu)
    RIGHT_OF; // beside the anchor (a submenu)
    FILL; // the whole window
}

// Options for `popup`.
//
// ```jai
// options := Popup_Options.{ placement = .AT_POINT };
// assert(options.dismiss_outside);
// ```
Popup_Options :: struct {
    placement: Popup_Placement = .BELOW;
    style: Node_Style; // of the popup's container; a zero background gets the theme's raised surface
    dismiss_outside: bool = true; // a click outside, or Escape, closes it
    captures_keys: bool; // swallows every key and text event while it is the newest popup
    keeps_focus: bool; // a press inside it leaves the keyboard focus where it was, for a popup that the text beneath keeps typing into
    click_through: bool; // a click outside closes it and then reaches what is under it, instead of only closing it
    on_close: Handler; // runs once, when it is closed, whichever way
}

// A handle to an open popup. It stays safe to use after the popup closes: the calls then do nothing.
//
// ```jai
// ui := headless();
// defer free(*ui);
// nobody: Popup;
// assert(!is_open(nobody));
// ```
Popup :: struct {
    ui: *UI_State;
    id: u64;
}

// What an overlay is for.
Overlay_Kind :: enum u8 {
    POPUP;
    MENU;
    TOOLTIP;
    GHOST; // the drag ghost and drop highlight
}

// A key handler of an overlay. Returns whether it used the event.
Overlay_Keys :: struct {
    proc: (data: *void, overlay: *Overlay, event: Input_Event) -> bool;
    data: *void;
}

// One open popup. Internal: the app holds a `Popup`.
Overlay :: struct {
    id: u64;
    ui: *UI_State;
    kind: Overlay_Kind;
    scope: *Scope;
    node: *Node;
    options: Popup_Options;
    parent: u64; // the overlay this one belongs to (a submenu's menu); closing that closes this
    keys: Overlay_Keys;
    closing: bool;
    keeps_open_over: *Node; // a press on a clickable part of this node reaches it and leaves the overlay open (a menu bar's titles)
}

// Open a popup and build its content.
//
// - ui: the UI to open it in.
// - anchor: the rectangle it is placed against, in points. For `.AT_POINT` only the top left counts.
// - data: passed to `build`. It must outlive the popup.
// - build: declares the popup's widgets, with the popup as the open container.
// - options: placement and dismissal.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// frame(*ui);
// handle := popup(*ui, .{ 10, 10, 50, 20 }, *ui, (u: *UI_State) {
//     label("Hello");
// });
// frame(*ui);
// assert(is_open(handle));
// assert(find_label(*ui, "Hello").rect.y >= 30);
// close_popup(handle);
// frame(*ui);
// assert(!is_open(handle));
// ```
popup :: (ui: *UI_State, anchor: UI_Rect, data: *$D, build: (*D), options: Popup_Options = .{}) -> Popup {
    thunk: Popup_Thunk;
    thunk.data = data;
    thunk.build = cast((data: *void)) build;

    overlay := open_overlay(ui, anchor, .POPUP, .POPUP, options, *thunk, (data: *void, overlay: *Overlay) {
        thunk := cast(*Popup_Thunk) data;
        thunk.build(thunk.data);
    });

    return .{ ui, overlay.id };
}

// Whether the popup is still open.
//
// - popup: the handle `popup`, `open_menu` or the like returned.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(!is_open(.{ *ui, 7 }));
// ```
is_open :: (popup: Popup) -> bool {
    if !popup.ui return false;

    overlay := find_overlay(popup.ui, popup.id);

    return overlay != null && !overlay.closing;
}

// Close a popup, and the popups that belong to it. It disappears at the next frame. Closing one
// that is already closed does nothing.
//
// - popup: the handle to close.
//
// ```jai
// ui := headless();
// defer free(*ui);
// close_popup(.{ *ui, 7 });
// ```
close_popup :: (popup: Popup) {
    if !popup.ui return;

    overlay := find_overlay(popup.ui, popup.id);
    if overlay close_overlay(overlay);
}

// Close every popup that a click outside would close.
//
// - ui: the UI whose popups to close.
//
// ```jai
// ui := headless();
// defer free(*ui);
// close_all_popups(*ui);
// ```
close_all_popups :: (ui: *UI_State) {
    // Only those open now: an `on_close` may open another.
    for 0..ui.overlays.count - 1 {
        overlay := ui.overlays[it];

        if overlay.kind == .POPUP || overlay.kind == .MENU close_overlay(overlay);
    }
}

// How many popups and menus are open.
//
// - ui: the UI to count in.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(open_popup_count(*ui) == 0);
// ```
open_popup_count :: (ui: *UI_State) -> int {
    count := 0;

    for ui.overlays {
        if !it.closing && (it.kind == .POPUP || it.kind == .MENU) count += 1;
    }

    return count;
}

// The container node of an open popup, or null.
//
// - popup: the handle.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(popup_node(.{ *ui, 3 }) == null);
// ```
popup_node :: (popup: Popup) -> *Node {
    if !popup.ui return null;

    overlay := find_overlay(popup.ui, popup.id);
    if !overlay || overlay.closing return null;

    return overlay.node;
}

#scope_module

Popup_Thunk :: struct {
    data: *void;
    build: (data: *void);
}

find_overlay :: (ui: *UI_State, id: u64) -> *Overlay {
    for ui.overlays {
        if it.id == id return it;
    }

    return null;
}

// Make an overlay in its own scope and run `build(data, overlay)` with its container open.
open_overlay :: (ui: *UI_State, anchor: UI_Rect, kind: Overlay_Kind, role: Node_Role, options: Popup_Options, data: *void, build: (data: *void, overlay: *Overlay), parent: u64 = 0) -> *Overlay {
    push_ui(ui);
    defer pop_ui();

    overlay := New(Overlay);

    ui.next_overlay += 1;
    overlay.id = ui.next_overlay;
    overlay.ui = ui;
    overlay.kind = kind;
    overlay.options = options;
    overlay.parent = parent;
    overlay.scope = create_root_scope();
    array_add(*ui.overlays, overlay);

    push_scope(overlay.scope);
    defer pop_scope();

    r := context.reactive;
    outer := r.current;

    r.current = null;
    defer r.current = outer;

    array_add(*ui.stack, ui.overlay_root);
    style := options.style;
    node := widget(.CONTAINER, role, style);
    node.axis = .VERTICAL;
    node.placement = options.placement;
    node.anchor = anchor;
    pop(*ui.stack);

    overlay.node = node;

    if style.background.a == 0 && kind != .GHOST && kind != .TOOLTIP {
        bind(node, node, (node: *Node, bound: *Node) {
            t := theme();
            s := node.style;
            s.background = t.surface_overlay;
            s.border = t.border_width;
            s.border_color = t.outline_strong;
            s.radius = t.radius_large;
            s.shadow = .{ color = t.shadow, blur = 24, offset_y = 8, spread = -2 };
            set_style(node, s);
        });
    }

    array_add(*ui.stack, node);
    build(data, overlay);
    pop(*ui.stack);

    return overlay;
}

// Mark an overlay and the ones that belong to it closed. They are freed by `update_overlays`, so
// a handler may close the popup its own node sits in.
close_overlay :: (overlay: *Overlay) {
    if overlay.closing return;

    overlay.closing = true;

    for overlay.ui.overlays {
        if it.parent == overlay.id close_overlay(it);
    }

    handler := overlay.options.on_close;
    if handler.proc handler.proc(handler.data);
}

// Free the overlays that were closed, and everything they built.
update_overlays :: (ui: *UI_State) {
    i := ui.overlays.count - 1;

    while i >= 0 {
        overlay := ui.overlays[i];

        if overlay.closing {
            array_ordered_remove_by_index(*ui.overlays, i);
            free(overlay.scope);
            free(overlay);
        }

        i -= 1;
    }
}

free_overlays :: (ui: *UI_State) {
    for ui.overlays free(it);
    array_free(ui.overlays);
}

// The overlay a click outside closes first: the newest popup or menu still open.
top_dismissible :: (ui: *UI_State) -> *Overlay {
    for < ui.overlays {
        if !it.closing && (it.kind == .POPUP || it.kind == .MENU) return it;
    }

    return null;
}

// A pointer press arrives. Returns whether the overlays used it: a left click outside every
// popup closes them and goes no further; other buttons close them and carry on.
overlay_mouse_down :: (ui: *UI_State, button: Mouse_Button) -> bool {
    hide_tooltip(ui);

    if !top_dismissible(ui) return false;

    for ui.overlays {
        if it.closing || (it.kind != .POPUP && it.kind != .MENU) continue;
        if contains(it.node.rect, ui.input.mouse_x, ui.input.mouse_y) return false;
        if it.keeps_open_over && pressed_inside(ui, it.keeps_open_over) return false;
    }

    closed, through := dismiss_overlays(ui);

    return button == .LEFT && !(closed && through);
}

// Close every popup and menu that something outside them closes. Returns whether one was open, and whether all of them
// let a click through.
dismiss_overlays :: (ui: *UI_State) -> (closed: bool, through: bool) {
    closed := false;
    through := true;

    // Only those open now, not one an `on_close` opens.
    for 0..ui.overlays.count - 1 {
        overlay := ui.overlays[it];

        if !overlay.closing && (overlay.kind == .POPUP || overlay.kind == .MENU) && overlay.options.dismiss_outside {
            closed = true;
            if !overlay.options.click_through through = false;

            close_overlay(overlay);
        }
    }

    return closed, through;
}

// Whether a press on `node` leaves the keyboard focus alone: it is inside a popup that asked for that.
presses_keep_focus :: (ui: *UI_State, node: *Node) -> bool {
    for ui.overlays {
        if it.closing || !it.options.keeps_focus continue;

        inside := node;

        while inside && inside != it.node inside = inside.parent;

        if inside return true;
    }

    return false;
}

// Whether the pointer is on something that takes clicks inside `node`, not on its bare background.
pressed_inside :: (ui: *UI_State, node: *Node) -> bool {
    hit := hit_test(ui, ui.input.mouse_x, ui.input.mouse_y);

    if hit == node return false;

    while hit && hit != node hit = hit.parent;

    return hit != null;
}

// A key, text or command event arrives. Returns whether the overlays used it.
overlay_key :: (ui: *UI_State, event: Input_Event) -> bool {
    if event.kind == .KEY {
        hide_tooltip(ui);
        if drag_key(ui, event) return true;
    }

    top := top_dismissible(ui);

    if !top return false;

    if event.kind == .KEY && event.key == .ESCAPE {
        if top.options.dismiss_outside close_overlay(top);
        return true;
    }

    if event.kind == .KEY && top.keys.proc && top.keys.proc(top.keys.data, top, event) return true;

    return top.options.captures_keys;
}

// Where a popup goes: next to its anchor, kept inside the window.
placed_rect :: (ui: *UI_State, node: *Node) -> UI_Rect {
    w := node.natural.x;
    h := node.natural.y;
    a := node.anchor;
    room := ui.size;
    x := a.x;
    y := a.y;

    if node.placement == .FILL return .{ 0, 0, room.x, room.y };

    if node.placement == .RIGHT_OF {
        x = a.x + a.w;
        if x + w > room.x && a.x - w >= 0 x = a.x - w;
    } else if node.placement == .BELOW {
        y = a.y + a.h;
        if y + h > room.y && a.y - h >= 0 y = a.y - h;
    } else {
        if x + w > room.x && a.x - w >= 0 x = a.x - w;
        if y + h > room.y && a.y - h >= 0 y = a.y - h;
    }

    x = clamp(x, 0, max(room.x - w, 0));
    y = clamp(y, 0, max(room.y - h, 0));

    return .{ x, y, w, h };
}
