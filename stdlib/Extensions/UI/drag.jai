// Drag and drop between nodes.
//
// A node with a drag source starts a drag when the pointer is pressed on it (or on a child of it)
// and moves a few points. While the drag lasts a ghost label follows the pointer and the drop
// target under it, if it accepts the payload, is highlighted (a target that refuses it is outlined as
// refused). Releasing over a target runs its
// `on_drop`; releasing anywhere else, or pressing Escape, cancels. A node that started a drag gets
// no click for that press. Dock tab dragging is separate and unaffected.

// What a drag carries: a kind that targets filter on, a number and a pointer for the app's use,
// and the text shown in the ghost.
//
// ```jai
// payload := Drag_Payload.{ kind = "asset", id = 7, label = "wall.png" };
// assert(payload.kind == "asset");
// ```
Drag_Payload :: struct {
    kind: string; // what sort of thing: "entity", "asset", ...
    id: s64;
    data: *void;
    label: string;
}

// Where a drop or a hover happened, for the target to decide what it means.
//
// ```jai
// info := Drop_Info.{ fy = 0.9 };
// assert(info.fy > 0.75);
// ```
Drop_Info :: struct {
    target: *Node;
    x: float; // the pointer, in points
    y: float;
    fx: float; // the pointer within the target: 0 at its left edge, 1 at its right
    fy: float; // 0 at its top, 1 at its bottom: a tree row reads it as before, onto or after
}

// How a drop target shows that it would take the payload under the pointer.
//
// ```jai
// assert(Drop_Mark.INSERTION != Drop_Mark.WHOLE);
// ```
Drop_Mark :: enum {
    WHOLE; // the whole target is tinted
    INSERTION; // a line at the edge of the target nearest the pointer: between the items of a list or strip
    HALF; // the half of the target the pointer is in, left or right
    ZONES; // the zone the pointer is in, see `drop_zone_in`: the half beside an edge, or the whole target in the middle
}

// Where in a target a drop lands: the middle, or one of the four edges. Panes and editors read it to put the payload
// into the target or to split the target and put it beside.
//
// ```jai
// assert(Drop_Zone.LEFT != Drop_Zone.CENTER);
// ```
Drop_Zone :: enum u8 {
    CENTER; // into the target
    LEFT; // beside it: the payload takes the left half
    RIGHT;
    TOP;
    BOTTOM;
}

// The zone of `rect` that a point is in, and the part of `rect` a payload dropped there takes. A point within a quarter of
// the width or height of an edge is on that edge; the left and right edges win in the corners.
//
// - rect: the target.
// - x: the point.
// - y: the point.
//
// ```jai
// zone, taken := drop_zone_in(.{ 0, 0, 200, 100 }, 10, 50);
// assert(zone == .LEFT && taken.w == 100);
// zone, taken = drop_zone_in(.{ 0, 0, 200, 100 }, 100, 50);
// assert(zone == .CENTER && taken.w == 200);
// ```
drop_zone_in :: (rect: UI_Rect, x: float, y: float) -> Drop_Zone, UI_Rect {
    if rect.w <= 0 || rect.h <= 0 return .CENTER, rect;

    fx := (x - rect.x) / rect.w;
    fy := (y - rect.y) / rect.h;

    if fx < DROP_EDGE return .LEFT, .{ rect.x, rect.y, rect.w / 2, rect.h };
    if fx > 1 - DROP_EDGE return .RIGHT, .{ rect.x + rect.w / 2, rect.y, rect.w / 2, rect.h };
    if fy < DROP_EDGE return .TOP, .{ rect.x, rect.y, rect.w, rect.h / 2 };
    if fy > 1 - DROP_EDGE return .BOTTOM, .{ rect.x, rect.y + rect.h / 2, rect.w, rect.h / 2 };

    return .CENTER, rect;
}

// The zone of the target that a drop or a hover is at.
//
// - info: what the handler was given.
//
// ```jai
// info := Drop_Info.{ fx = 0.9, fy = 0.5 };
// assert(drop_zone(info) == .RIGHT);
// ```
drop_zone :: (info: Drop_Info) -> Drop_Zone {
    zone, _ := drop_zone_in(.{ 0, 0, 1, 1 }, info.fx, info.fy);

    return zone;
}

// A procedure that is told about a drag over or onto a target. Make one with `drop_handler`.
Drop_Handler :: struct {
    proc: (data: *void, payload: *Drag_Payload, info: Drop_Info);
    data: *void;
}

// A `Drop_Handler` that calls `proc(data, payload, info)`.
//
// - data: passed to `proc`. It must outlive the node the handler is given to.
// - proc: what to run.
//
// ```jai
// count := 0;
// drop := drop_handler(*count, (n: *int, payload: *Drag_Payload, info: Drop_Info) {
//     n.* += 1;
// });
// payload: Drag_Payload;
// drop.proc(drop.data, *payload, .{});
// assert(count == 1);
// ```
drop_handler :: (data: *$D, proc: (*D, *Drag_Payload, Drop_Info)) -> Drop_Handler {
    return .{ cast((data: *void, payload: *Drag_Payload, info: Drop_Info)) proc, data };
}

// A procedure that says whether a target would take a payload of the kind it accepts, such as a
// slot that wants one component type. Make one with `drop_check`.
Drop_Check :: struct {
    proc: (data: *void, payload: *Drag_Payload) -> bool;
    data: *void;
}

// A `Drop_Check` that calls `proc(data, payload)`.
//
// - data: passed to `proc`. It must outlive the node the check is given to.
// - proc: returns whether the target takes the payload.
//
// ```jai
// limit := 5;
// check := drop_check(*limit, (n: *int, payload: *Drag_Payload) -> bool {
//     return payload.id < n.*;
// });
// payload := Drag_Payload.{ id = 3 };
// assert(check.proc(check.data, *payload));
// payload.id = 9;
// assert(!check.proc(check.data, *payload));
// ```
drop_check :: (data: *$D, proc: (*D, *Drag_Payload) -> bool) -> Drop_Check {
    return .{ cast((data: *void, payload: *Drag_Payload) -> bool) proc, data };
}

// Let a node be dragged, carrying a payload.
//
// - node: the widget to drag from; its children drag it too.
// - kind: what it carries; a target accepts by kind.
// - label: the text of the ghost that follows the pointer. It is copied.
// - id: a number for the app's use, such as the entity or asset id.
// - data: a pointer for the app's use. It must outlive the drag.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     drag_source(list_item("Cube"), "entity", "Cube", id = 4);
// });
// frame(*ui);
// assert(find_label(*ui, "Cube") != null);
// ```
drag_source :: (node: *Node, kind: string, label: string, id: s64 = 0, data: *void = null) -> *Node {
    source := scoped_new(Drag_Source);
    source.payload = .{ copy_string(kind), id, data, copy_string(label) };

    on_cleanup(source, (source: *Drag_Source) {
        free(source.payload.kind.data);
        free(source.payload.label.data);
    });

    node.drag_source = source;

    return node;
}

// Change what a drag source carries, for a source whose value changes after it was made (a field
// that shows the text it carries). A drag already under way keeps the payload it began with.
//
// - node: a node made with `drag_source`; anything else is left alone.
// - label: the new ghost text. It is copied.
// - id: the new number.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     node := drag_source(list_item("Colour"), "color", "#ff0000", id = 1);
//     update_drag_source(node, "#00ff00", 2);
//     assert(node.drag_source.payload.label == "#00ff00" && node.drag_source.payload.id == 2);
// });
// frame(*ui);
// ```
update_drag_source :: (node: *Node, label: string, id: s64) {
    source := node.drag_source;
    if !source return;

    if source.payload.label != label {
        free(source.payload.label.data);
        source.payload.label = copy_string(label);
    }

    source.payload.id = id;
}

// Let a node receive drops of one kind of payload.
//
// - node: the widget that accepts drops; so do its children that are not targets themselves.
// - accepts: the payload kind it takes; empty takes any.
// - on_drop: runs when a payload is released over it.
// - on_hover: runs on every pointer move while a payload it accepts is over it.
// - can_drop: when set, asked on every pointer move whether the payload would really be taken.
//   A payload of the right kind that it refuses is shown as refused (see `drop_refused_under_pointer`)
//   and releasing over the node does nothing. It must not change anything.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     drop_target(list_item("Folder"), "entity", drop_handler(u, (u: *UI_State, payload: *Drag_Payload, info: Drop_Info) {}));
// });
// frame(*ui);
// assert(find_label(*ui, "Folder").drop_target != null);
// ```
drop_target :: (node: *Node, accepts: string, on_drop: Drop_Handler, on_hover: Drop_Handler = .{}, can_drop: Drop_Check = .{}, mark: Drop_Mark = .WHOLE) -> *Node {
    target := scoped_new(Drop_Target);
    target.mark = mark;
    target.accepts = copy_string(accepts);
    target.on_drop = on_drop;
    target.on_hover = on_hover;
    target.can_drop = can_drop;

    on_cleanup(target, (target: *Drop_Target) {
        free(target.accepts.data);
    });

    node.drop_target = target;

    return node;
}

// The payload being dragged, or null when no drag is under way.
//
// - ui: the UI to ask.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(dragging(*ui) == null);
// ```
dragging :: (ui: *UI_State) -> *Drag_Payload {
    if !ui.drag.active return null;
    return *ui.drag.payload;
}

// The node that would take the drop if the pointer were released now, or null.
//
// - ui: the UI to ask.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(drop_target_under_pointer(*ui) == null);
// ```
drop_target_under_pointer :: (ui: *UI_State) -> *Node {
    return ui.drag.target;
}

// The drop target the pointer is over that would not take the payload: it is of another kind, or its
// `can_drop` said no. Null when no drag is under way, when a target takes the payload, or when the
// pointer is over no target. The ghost paints it with the error colour.
//
// - ui: the UI to ask.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(drop_refused_under_pointer(*ui) == null);
// ```
drop_refused_under_pointer :: (ui: *UI_State) -> *Node {
    return ui.drag.refused;
}

// Stop a drag without dropping. Does nothing when none is under way.
//
// - ui: the UI whose drag to cancel.
//
// ```jai
// ui := headless();
// defer free(*ui);
// cancel_drag(*ui);
// ```
cancel_drag :: (ui: *UI_State) {
    end_drag(ui);
    ui.drag.candidate = null;
}

// A drag source. Internal: `drag_source` makes it.
Drag_Source :: struct {
    payload: Drag_Payload; // its strings are owned by the source
}

// A drop target. Internal: `drop_target` makes it.
Drop_Target :: struct {
    accepts: string;
    on_drop: Drop_Handler;
    on_hover: Drop_Handler;
    can_drop: Drop_Check;
    mark: Drop_Mark;
}

// The drag in progress. Internal.
Drag_State :: struct {
    candidate: *Node; // the source pressed, until the pointer has moved far enough
    active: bool;
    source: *Node;
    payload: Drag_Payload; // a copy: its strings are owned here
    target: *Node; // the node that accepts a drop at the pointer
    refused: *Node; // the nearest target at the pointer when none accepts
    ghost: u64; // the overlay holding the ghost
    ghost_node: *Node;
}

#scope_module

DROP_EDGE :: 0.25; // the part of a target's width or height at each edge that is that edge's zone

DRAG_START_DISTANCE :: 5.0; // points the pointer moves with the button down before a drag starts

// The nearest drag source at or above `node`.
source_at :: (node: *Node) -> *Node {
    while node {
        if node.drag_source return node;
        node = node.parent;
    }

    return null;
}

// A left press landed: remember the source under it, if any.
drag_press :: (ui: *UI_State) {
    ui.drag.candidate = source_at(ui.pressed);
}

// The pointer moved. Returns whether a drag owns it.
drag_update :: (ui: *UI_State) -> bool {
    drag := *ui.drag;

    if !drag.active {
        if !drag.candidate || !ui.input.mouse_down return false;

        moved := abs(ui.input.mouse_x - ui.input.drag_start_x) + abs(ui.input.mouse_y - ui.input.drag_start_y);

        if moved < DRAG_START_DISTANCE return false;

        begin_drag(ui);
    }

    aim_drag(ui);

    return true;
}

begin_drag :: (ui: *UI_State) {
    drag := *ui.drag;
    source := drag.candidate;
    original := source.drag_source.payload;

    drag.candidate = null;
    drag.active = true;
    drag.source = source;
    drag.payload = .{ copy_string(original.kind), original.id, original.data, copy_string(original.label) };

    // The press is over: the source gets no more of it, and no click.
    set_pressed(ui, null);
    hide_tooltip(ui);

    options: Popup_Options;
    options.placement = .FILL;
    options.dismiss_outside = false;

    overlay := open_overlay(ui, .{}, .GHOST, .GROUP, options, null, (data: *void, overlay: *Overlay) {
        leaf := widget(.LEAF, .CUSTOM, .{ grow = 1 });
        leaf.paint = ghost_paint;
        overlay.ui.drag.ghost_node = leaf;
    });

    drag.ghost = overlay.id;
}

// Find the target under the pointer and tell it, and repaint the ghost.
aim_drag :: (ui: *UI_State) {
    drag := *ui.drag;
    target: *Node;
    refused: *Node;
    node := ui.hover;

    while node {
        t := node.drop_target;

        if t {
            wanted := !t.accepts.count || t.accepts == drag.payload.kind;

            if wanted && (!t.can_drop.proc || t.can_drop.proc(t.can_drop.data, *drag.payload)) {
                target = node;
                break;
            }

            if !refused refused = node;
        }

        node = node.parent;
    }

    drag.target = target;
    drag.refused = refused;

    if target {
        handler := target.drop_target.on_hover;
        if handler.proc handler.proc(handler.data, *drag.payload, drop_info(ui, target));
    }

    if drag.ghost_node invalidate_paint(drag.ghost_node);
}

drop_info :: (ui: *UI_State, target: *Node) -> Drop_Info {
    r := target.rect;
    x := ui.input.mouse_x;
    y := ui.input.mouse_y;

    info: Drop_Info;
    info.target = target;
    info.x = x;
    info.y = y;
    info.fx = ifx r.w > 0 then clamp((x - r.x) / r.w, 0, 1) else 0.0;
    info.fy = ifx r.h > 0 then clamp((y - r.y) / r.h, 0, 1) else 0.0;

    return info;
}

// The left button came up. Returns whether a drag ended with it (so the press is no click).
drag_release :: (ui: *UI_State) -> bool {
    drag := *ui.drag;

    drag.candidate = null;

    if !drag.active return false;

    target := drag.target;
    info := drop_info(ui, ifx target then target else ui.root);
    payload := drag.payload;
    payload.kind = copy_string(payload.kind);
    payload.label = copy_string(payload.label);

    end_drag(ui);

    if target {
        handler := target.drop_target.on_drop;
        if handler.proc handler.proc(handler.data, *payload, info);
    }

    free(payload.kind.data);
    free(payload.label.data);

    return true;
}

end_drag :: (ui: *UI_State) {
    drag := *ui.drag;

    if drag.ghost {
        overlay := find_overlay(ui, drag.ghost);
        if overlay close_overlay(overlay);
    }

    if drag.active {
        free(drag.payload.kind.data);
        free(drag.payload.label.data);
    }

    drag.* = .{ candidate = drag.candidate };
}

// Escape cancels a drag. Returns whether the key was used.
drag_key :: (ui: *UI_State, event: Input_Event) -> bool {
    if !ui.drag.active return false;

    if event.key == .ESCAPE {
        cancel_drag(ui);
        return true;
    }

    return false;
}

// Forget nodes that are going away.
drag_forget :: (ui: *UI_State, node: *Node) {
    drag := *ui.drag;

    if drag.candidate == node drag.candidate = null;
    if drag.source == node drag.source = null;
    if drag.target == node drag.target = null;
    if drag.refused == node drag.refused = null;
    if drag.ghost_node == node drag.ghost_node = null;
}

free_drag :: (ui: *UI_State) {
    if ui.drag.active {
        free(ui.drag.payload.kind.data);
        free(ui.drag.payload.label.data);
    }
}

// The drop highlight over the target and the ghost label at the pointer.
ghost_paint :: (ui: *UI_State, node: *Node) {
    drag := *ui.drag;

    if !drag.active return;

    t := theme();

    colour := ifx drag.refused then t.error else t.accent;
    marked := ifx drag.target then drag.target else drag.refused;

    if marked {
        r := marked.rect;
        mark := ifx drag.target then marked.drop_target.mark else Drop_Mark.WHOLE;
        after := ui.input.mouse_x >= r.x + r.w / 2;

        if mark == .INSERTION {
            width := 2 * t.border_width;
            x := ifx after then r.x + r.w - width / 2 else r.x - width / 2;

            draw_rect(ui, .{ x, r.y + 2, width, max(r.h - 4, 0) }, colour, width / 2);
        } else if mark == .ZONES {
            _, taken := drop_zone_in(r, ui.input.mouse_x, ui.input.mouse_y);

            draw_rect(ui, taken, with_alpha(colour, 0.18), t.radius_small, t.border_width * 2, colour);
        } else if mark == .HALF {
            half := UI_Rect.{ ifx after then r.x + r.w / 2 else r.x, r.y, r.w / 2, r.h };

            draw_rect(ui, half, with_alpha(colour, 0.18), t.radius_small, t.border_width * 2, colour);
        } else {
            draw_rect(ui, r, with_alpha(colour, 0.18), t.radius_small, t.border_width * 2, colour);
        }
    }

    style := Text_Style.{ size = t.font_size, color = t.accent_text };
    width := text_width(*ui.text, drag.payload.label, style) + t.padding * 2;
    height := font_metrics(*ui.text, style.font, style.size).line_height + t.item_padding * 2;
    x := clamp(ui.input.mouse_x + 14, 0, max(ui.size.x - width, 0));
    y := clamp(ui.input.mouse_y + 14, 0, max(ui.size.y - height, 0));

    draw_rect(ui, .{ x, y, width, height }, with_alpha(colour, 0.92), t.radius_small);
    draw_text(ui, x + t.padding, y + t.item_padding, drag.payload.label, style);
}
