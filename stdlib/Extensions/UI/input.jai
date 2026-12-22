// Input events and how they reach widgets.
//
// The platform loop (or a test) queues `Input_Event`s with `send_*`. At the start of a frame they
// are applied against the previous frame's layout: the pointer hit-tests the tree to find the
// hovered and pressed nodes, scrolling reaches the scroll container under the pointer, and
// clicks, keys and text go to the handlers of the node that has them (`on_click`, `on_input`,
// `ui.on_key`).

// Mouse buttons.
//
// ```jai
// button := Mouse_Button.RIGHT;
// assert(button != .LEFT);
// ```
Mouse_Button :: enum u8 {
    LEFT;
    RIGHT;
    MIDDLE;
}

// Which modifier keys are held. `primary_held` is Cmd on macOS and Ctrl elsewhere.
//
// ```jai
// mods := Modifiers.{ ctrl = true };
// assert(mods.ctrl && !mods.shift);
// ```
Modifiers :: struct {
    shift: bool;
    ctrl: bool;
    alt: bool;
    super: bool; // Cmd on macOS, the Windows key elsewhere
}

// Whether the platform's main shortcut modifier is held.
//
// - mods: the modifiers to check.
//
// ```jai
// mods := Modifiers.{ ctrl = true, shift = true };
// shortcut := primary_held(mods); // Ctrl on Windows and Linux, Cmd on macOS
// ```
primary_held :: (mods: Modifiers) -> bool {
    #if OS == .MACOS return mods.super;
    else return mods.ctrl;
}

// What an input event is.
//
// ```jai
// kind := Input_Kind.KEY;
// assert(kind != .TEXT);
// ```
Input_Kind :: enum u8 {
    MOUSE_MOVE;
    MOUSE_DOWN;
    MOUSE_UP;
    SCROLL;
    KEY; // a key press or auto-repeat, with the key in `key`
    KEY_UP; // the key in `key` was let go; only a node with `wants_key_up` gets it
    TEXT; // typed text, as one code point in `character`
    COMMAND; // a native menu item without a shortcut; its ID is in `action`
    COMPOSITION; // marked UTF-8 text, or its commit/cancellation
    FOCUS_LOST; // sent to a node's `on_input` when it loses focus, or its window does
}

// A queued input event. Keys use the `Input` module's `Key_Code` (letters are their upper case ASCII).
Input_Event :: struct {
    kind: Input_Kind;
    action: u16; // COMMAND action ID
    x: float;
    y: float;
    button: Mouse_Button;
    key: Key_Code;
    repeat: bool;
    character: u32;
    mods: Modifiers;
    dx: float; // scroll amount in points, or in wheel notches when `notches` is set
    dy: float;
    notches: bool; // a SCROLL counts notches of a mouse wheel; a handler never sees this, it gets points
    composition: string; // owned by the input queue
    composition_cursor: int = -1;
    commit: bool;
    cancel: bool;
}

// The queued events, the pointer and the modifiers.
Input_State :: struct {
    events: [..] Input_Event; // queued, not yet applied
    mouse_x: float;
    mouse_y: float;
    mouse_down: bool;
    drag_start_x: float;
    drag_start_y: float;
    mods: Modifiers;
    cursor: Cursor_Kind; // the shape the node under the pointer asks for
}

// Queue a pointer move to (`x`, `y`) in points.
//
// - ui: the UI to queue the event on.
// - x: the new horizontal position.
// - y: the new vertical position.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// node := find_label(*ui, "Add");
// send_mouse_move(*ui, node.rect.x + 2, node.rect.y + 2);
// frame(*ui);
// assert(interaction_of(node).hovered);
// ```
send_mouse_move :: (ui: *UI_State, x: float, y: float) {
    array_add(*ui.input.events, .{ kind = .MOUSE_MOVE, x = x, y = y });
}

// Queue a button press at the position of the last queued move.
//
// - ui: the UI to queue the event on.
// - button: which button went down.
// - mods: the modifiers held, so Shift+click extends a selection.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// node := find_label(*ui, "Add");
// send_mouse_move(*ui, node.rect.x + 2, node.rect.y + 2);
// send_mouse_down(*ui);
// send_mouse_up(*ui);
// frame(*ui);
// assert(count == 1);
// ```
send_mouse_down :: (ui: *UI_State, button: Mouse_Button = .LEFT, mods: Modifiers = .{}) {
    array_add(*ui.input.events, .{ kind = .MOUSE_DOWN, button = button, mods = mods });
}

// Queue a button release at the position of the last queued move.
//
// - ui: the UI to queue the event on.
// - button: which button was released.
// - mods: the modifiers held.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     for column(.{ gap = 8, padding = 16 }) {
//         button("Add", .{ on_click = handler(n, (n: *int) {
//             n.* += 1;
//         }) });
//     }
// });
// frame(*ui);
// node := find_label(*ui, "Add");
// send_mouse_move(*ui, node.rect.x + 2, node.rect.y + 2);
// send_mouse_down(*ui);
// send_mouse_up(*ui);
// frame(*ui);
// assert(count == 1);
// ```
send_mouse_up :: (ui: *UI_State, button: Mouse_Button = .LEFT, mods: Modifiers = .{}) {
    array_add(*ui.input.events, .{ kind = .MOUSE_UP, button = button, mods = mods });
}

// Queue wheel or trackpad scrolling; positive `dy` scrolls the content up (towards its end).
//
// - ui: the UI to queue the event on.
// - dx: horizontal scroll in points.
// - dy: vertical scroll in points.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for scroll(.{ height = 100 }) {
//         for 0..29 label(tprint("line %", it));
//     }
// });
// frame(*ui);
// send_mouse_move(*ui, 50, 50);
// send_scroll(*ui, 0, 30);
// frame(*ui);
// assert(find_role(*ui, .SCROLL).scroll_y == 30);
// ```
send_scroll :: (ui: *UI_State, dx: float, dy: float) {
    array_add(*ui.input.events, .{ kind = .SCROLL, dx = dx, dy = dy });
}

// Queue turns of a notched mouse wheel. Each notch scrolls `WHEEL_NOTCH_LINES` lines of the widget under the pointer: a text
// editor's line, a terminal's row, a list's row. Precise deltas from a trackpad go through `send_scroll`.
//
// - ui: the UI to queue the event on.
// - dx: horizontal notches.
// - dy: vertical notches; positive scrolls the content up (towards its end).
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for scroll(.{ height = 100 }) {
//         for 0..29 label(tprint("line %", it));
//     }
// });
// frame(*ui);
// send_mouse_move(*ui, 50, 50);
// send_wheel(*ui, 0, 1);
// frame(*ui);
// assert(find_role(*ui, .SCROLL).scroll_y > 0);
// ```
send_wheel :: (ui: *UI_State, dx: float, dy: float) {
    array_add(*ui.input.events, .{ kind = .SCROLL, dx = dx, dy = dy, notches = true });
}

// Queue a key press.
//
// - ui: the UI to queue the event on.
// - key: the key pressed.
// - mods: the modifiers held.
// - repeat: true for an auto-repeat rather than a fresh press.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// set_contents(*edit, "hi");
// ui := headless();
// defer free(*ui);
// mount(*ui, *edit, (e: *Text_Edit) {
//     for column() {
//         text_field(e);
//     }
// });
// frame(*ui);
// click(*ui, find_role(*ui, .TEXT_FIELD));
// frame(*ui);
// move_caret(*edit, 2);
// send_key(*ui, .BACKSPACE);
// frame(*ui);
// assert(contents(*edit) == "h");
// ```
send_key :: (ui: *UI_State, key: Key_Code, mods: Modifiers = .{}, repeat: bool = false) {
    array_add(*ui.input.events, .{ kind = .KEY, key = key, mods = mods, repeat = repeat });
}

// Queue the release of a key. Only a widget that follows held keys, such as `gpu_view`, gets it, while it has focus.
//
// - ui: the UI to queue the event on.
// - key: the key let go.
// - mods: the modifiers still held.
//
// ```jai
// #import "Extensions/WebGPU";
// ui := headless();
// defer free(*ui);
// held := 0;
// mount(*ui, *held, (held: *int) {
//     gpu_view(signal(cast(WGPUTextureView) null), .{ on_input = gpu_input_handler(held, (held: *int, event: Gpu_View_Event) {
//         if event.kind == .KEY held.* += 1;
//         if event.kind == .KEY_UP held.* -= 1;
//     }) });
// });
// frame(*ui);
// focus_node(*ui, find_role(*ui, .CUSTOM));
// send_key(*ui, .SPACEBAR);
// frame(*ui);
// assert(held == 1);
// send_key_up(*ui, .SPACEBAR);
// frame(*ui);
// assert(held == 0);
// ```
send_key_up :: (ui: *UI_State, key: Key_Code, mods: Modifiers = .{}) {
    array_add(*ui.input.events, .{ kind = .KEY_UP, key = key, mods = mods });
}

// Queue typed text, one event per code point.
//
// - ui: the UI to queue the events on.
// - text: the UTF-8 text typed.
//
// ```jai
// edit: Text_Edit;
// defer free(*edit);
// ui := headless();
// defer free(*ui);
// mount(*ui, *edit, (e: *Text_Edit) {
//     for column() {
//         text_field(e);
//     }
// });
// frame(*ui);
// click(*ui, find_role(*ui, .TEXT_FIELD));
// frame(*ui);
// send_text(*ui, "hello");
// frame(*ui);
// assert(contents(*edit) == "hello");
// ```
send_text :: (ui: *UI_State, text: string) {
    i := 0;

    while i < text.count {
        code, size := decode_at(text, i);
        array_add(*ui.input.events, .{ kind = .TEXT, character = code });
        i += size;
    }
}

// Queues a command from a menu item with no keyboard equivalent. The focused node's `on_input`
// receives it with the ID in `action`. This also supports windowless menu-routing tests.
send_command :: (ui: *UI_State, action: u16) {
    array_add(*ui.input.events, .{ kind = .COMMAND, action = action });
}

// Queue marked UTF-8 text. Updates do not change the document; commit replaces the selection once.
// `cancel` discards the preedit. The queue copies `text`, so the caller may release it immediately.
//
// ```jai
// ui := headless();
// defer free(*ui);
// send_composition(*ui, "かな");
// send_composition(*ui, "仮名", commit = true);
// ```
send_composition :: (ui: *UI_State, text: string, commit: bool = false, cancel: bool = false, cursor: int = -1) {
    array_add(*ui.input.events, .{ kind = .COMPOSITION, composition = copy_string(text), composition_cursor = cursor, commit = commit, cancel = cancel });
}

#scope_module

// Whether `mods` make a key a shortcut of the widget that has the keyboard. Windows reports AltGr as Ctrl+Alt, and that
// pair types characters, so it is none.
command_held :: (mods: Modifiers) -> bool {
    #if OS != .MACOS {
        if mods.alt return false;
    }

    return primary_held(mods);
}

free_input :: (input: *Input_State) {
    for input.events free(it.composition.data);
    array_free(input.events);
}

// Apply the queued events against the layout of the last frame, calling the handlers they reach.
// What the handlers set is picked up by the `flush` that follows.
process_input :: (ui: *UI_State) {
    input := *ui.input;

    // A handler may queue more input; those events wait for the next frame.
    events := input.events;
    empty: [..] Input_Event;

    input.events = empty;

    root := root_ui(ui);
    if events.count root.last_input_time = ui.now;
    if root.report root.report.events += events.count;

    for event: events {
        // A popup an earlier event closed is gone for this one, so it cannot be clicked or typed into again.
        update_overlays(ui);

        if event.kind == {
            case .MOUSE_MOVE;
                input.mouse_x = event.x;
                input.mouse_y = event.y;
                set_hover(ui, hit_test(ui, event.x, event.y));

                if drag_scrollbar(ui) {
                    // a held thumb owns the pointer
                } else if !input.mouse_down && !ui.pressed {
                    hover_scrollbars(ui);
                }

                if ui.bar_drag {
                    // the thumb moved the view
                } else if drag_update(ui) {
                    // a drag owns the pointer
                } else if ui.pressed {
                    route_to_pressed(ui, event);
                } else if ui.other_pressed {
                    route_to_node(ui, ui.other_pressed, event);
                } else if ui.hover && ui.hover.wants_hover {
                    route_to_node(ui, ui.hover, event);
                }
            case .MOUSE_DOWN;
                set_keyboard_mode(ui, false);
                input.mods = event.mods;
                if overlay_mouse_down(ui, event.button) continue;

                if event.button != .LEFT {
                    press_other_button(ui, event);
                    continue;
                }

                input.mouse_down = true;
                input.drag_start_x = input.mouse_x;
                input.drag_start_y = input.mouse_y;
                set_hover(ui, hit_test(ui, input.mouse_x, input.mouse_y));

                if press_scrollbar(ui) continue;

                set_pressed(ui, ui.hover);
                drag_press(ui);
                count_clicks(ui, input.mouse_x, input.mouse_y);
                if !presses_keep_focus(ui, ui.hover) set_focus(ui, focusable_at(ui.hover));

                route_to_pressed(ui, event);
            case .MOUSE_UP;
                input.mods = event.mods;

                if event.button != .LEFT {
                    release_other_button(ui, event);
                    continue;
                }

                set_hover(ui, hit_test(ui, input.mouse_x, input.mouse_y));

                if release_scrollbar(ui) {
                    input.mouse_down = false;
                    continue;
                }

                if drag_release(ui) {
                    input.mouse_down = false;
                    set_pressed(ui, null);
                    continue;
                }

                target := ui.pressed;

                route_to_pressed(ui, event);
                input.mouse_down = false;
                set_pressed(ui, null);

                if target && target == ui.hover {
                    click := target.on_click;
                    if click.proc click.proc(click.data);

                    double := target.on_double_click;
                    if ui.click_count >= 2 && double.proc double.proc(double.data);
                }
            case .SCROLL;
                hide_tooltip(ui);
                scroll_at_pointer(ui, event);
            case .KEY;
                set_keyboard_mode(ui, true);
                input.mods = event.mods;
                deliver_to_focus(ui, event);
            case .KEY_UP;
                input.mods = event.mods;
                if ui.focus && ui.focus.wants_key_up route_to_node(ui, ui.focus, event);
            case .COMMAND; #through;
            case .TEXT; #through;
            case .COMPOSITION;
                deliver_to_focus(ui, event);
            case .FOCUS_LOST;
                // `set_focus` sends it straight to the node that loses focus; it is never queued.
        }

        free(event.composition.data);
    }

    array_free(events);
}

finish_input :: (ui: *UI_State) {}

count_clicks :: (ui: *UI_State, x: float, y: float) {
    close := abs(x - ui.last_click_x) < 4 && abs(y - ui.last_click_y) < 4;

    if close && ui.now - ui.last_click_time < DOUBLE_CLICK_SECONDS {
        ui.click_count += 1;
    } else {
        ui.click_count = 1;
    }

    ui.last_click_time = ui.now;
    ui.last_click_x = x;
    ui.last_click_y = y;
}

route_to_pressed :: (ui: *UI_State, event: Input_Event) {
    route_to_node(ui, ui.pressed, event);
}

route_to_node :: (ui: *UI_State, node: *Node, event: Input_Event) {
    if node && node.on_input.proc node.on_input.proc(node.on_input.data, ui, node, event);
}

// A right or middle button went down: a node that asked for every button gets it, and the
// following moves and the release, wherever the pointer goes.
press_other_button :: (ui: *UI_State, event: Input_Event) {
    if ui.other_pressed return;

    node := hit_test(ui, ui.input.mouse_x, ui.input.mouse_y);

    if !node || !node.all_buttons return;

    ui.other_pressed = node;
    ui.other_button = event.button;
    set_focus(ui, focusable_at(node));
    route_to_node(ui, node, event);
}

release_other_button :: (ui: *UI_State, event: Input_Event) {
    if !ui.other_pressed || ui.other_button != event.button return;

    node := ui.other_pressed;

    ui.other_pressed = null;
    route_to_node(ui, node, event);
}

deliver_to_focus :: (ui: *UI_State, event: Input_Event) {
    if overlay_key(ui, event) return;

    if ui.on_key.proc && ui.on_key.proc(ui.on_key.data, ui, event) return;

    if event.kind == .KEY && event.key == .TAB && move_focus(ui, event.mods) return;

    node := ui.focus;

    if !node return;

    if node.on_input.proc {
        node.on_input.proc(node.on_input.data, ui, node, event);
    } else if event.kind == .KEY && !event.repeat && (event.key == .ENTER || event.key == .SPACEBAR) && node.on_click.proc {
        node.on_click.proc(node.on_click.data);
    }
}

// Tab moves the keyboard focus to the next widget in the tree, Shift+Tab to the one before, around the ends. Inside an
// open popup it stays among the popup's widgets. A widget that types a tab keeps it: a text editor, or a custom one
// with `on_input` such as a terminal. Returns whether the key was used.
move_focus :: (ui: *UI_State, mods: Modifiers) -> bool {
    if mods.ctrl || mods.alt || mods.super return false;

    focused := ui.focus;

    if focused && focused.on_input.proc && (focused.role == .TEXT_EDITOR || focused.role == .CUSTOM) return false;

    top := top_dismissible(ui);
    nodes: [..] *Node;
    nodes.allocator = temp;

    collect_focusable(ifx top then top.node else ui.root, *nodes);

    if !nodes.count return false;

    found := -1;

    for nodes if it == focused found = it_index;

    next: int;

    if found < 0 {
        next = ifx mods.shift then nodes.count - 1 else 0;
    } else {
        next = (found + (ifx mods.shift then nodes.count - 1 else 1)) % nodes.count;
    }

    set_focus(ui, nodes[next]);
    bring_into_view(nodes[next]);

    return true;
}

// The focusable nodes under `node`, in tree order.
collect_focusable :: (node: *Node, into: *[..] *Node) {
    if !node return;

    if node.focusable array_add(into, node);

    for node.children collect_focusable(it, into);
}

// Scroll each scroll area around `node` just far enough to show it, as the last layout placed it.
bring_into_view :: (node: *Node) {
    rect := node.rect;
    area := node.parent;

    while area {
        if area.scrolls {
            style := area.style;
            inner := inset(area.rect, style.padding);
            dx := shift_to_show(rect.x, rect.w, inner.x, inner.w);
            dy := shift_to_show(rect.y, rect.h, inner.y, inner.h);

            // jailint: allow(float_equality): zero is exactly what `shift_to_show` gives when it is on show
            if dx != 0 || dy != 0 {
                scroll_by(area, dx, dy);
                rect.x -= dx;
                rect.y -= dy;
            }
        }

        area = area.parent;
    }
}

// How far to scroll so that `at .. at + size` shows in `from .. from + room`; the start wins when it cannot all show.
shift_to_show :: (at: float, size: float, from: float, room: float) -> float {
    if at < from return at - from;
    if at + size > from + room return min(at + size - (from + room), at - from);

    return 0;
}

hit_test :: (ui: *UI_State, x: float, y: float) -> *Node {
    if !ui.root return null;

    if ui.overlay_root {
        found := hit_node(ui.overlay_root, x, y);
        if found return found;
    }

    return hit_node(ui.root, x, y);
}

hit_node :: (node: *Node, x: float, y: float) -> *Node {
    if node.kind != .FRAGMENT && !contains(node.clip, x, y) return null;

    for < node.children {
        found := hit_node(it, x, y);
        if found return found;
    }

    if node.pointer && contains(node.rect, x, y) return node;

    return null;
}

focusable_at :: (node: *Node) -> *Node {
    while node {
        if node.focusable return node;
        node = node.parent;
    }

    return null;
}

// The innermost node under the pointer that takes scrolling: a scroll container scrolls itself, a
// node with an `on_input` handler receives the event.
// The wheel goes to the innermost handler that takes it or scroll area that can still move that
// way, so a list inside a scrolled page scrolls the page once it reaches its end.
scroll_at_pointer :: (ui: *UI_State, event: Input_Event) {
    node := hit_test(ui, ui.input.mouse_x, ui.input.mouse_y);

    while node {
        // Notches become points here, by the line height of the node that takes them: the one rule every scroller shares.
        points := event;

        if event.notches {
            line := wheel_line_height(ui, node);

            points.dx = event.dx * WHEEL_NOTCH_LINES * line;
            points.dy = event.dy * WHEEL_NOTCH_LINES * line;
            points.notches = false;
        }

        if node.on_input.proc && node.takes_wheel {
            node.on_input.proc(node.on_input.data, ui, node, points);
            return;
        }

        if node.scrolls && can_scroll(node, points.dx, points.dy) {
            scroll_by(node, points.dx, points.dy);
            return;
        }

        node = node.parent;
    }
}

// Lines one notch of a mouse wheel scrolls.
WHEEL_NOTCH_LINES :: 3.0;

// The points one line of `node`'s content takes: its own `line_height`, else a line of the interface font.
wheel_line_height :: (ui: *UI_State, node: *Node) -> float {
    if node.line_height > 0 return node.line_height;

    return font_metrics(*ui.text, .SANS, theme().font_size).line_height;
}

// Whether scrolling `node` by (`dx`, `dy`) would move its content.
can_scroll :: (node: *Node, dx: float, dy: float) -> bool {
    style := node.style;
    room_x := node.content.x - max(node.rect.w - 2 * (style.padding + style.padding_x), 0);
    room_y := node.content.y - max(node.rect.h - 2 * (style.padding + style.padding_y), 0);

    if dx > 0 && node.scroll_x < room_x return true;
    if dx < 0 && node.scroll_x > 0 return true;
    if dy > 0 && node.scroll_y < room_y return true;
    if dy < 0 && node.scroll_y > 0 return true;

    return false;
}

scroll_by :: (node: *Node, dx: float, dy: float) {
    node.scroll_x += dx;
    node.scroll_y += dy;
    mark_arrange(node);
    wake_scrollbar(node);
}

DOUBLE_CLICK_SECONDS :: 0.4;
