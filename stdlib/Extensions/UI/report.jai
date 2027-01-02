// The widget report: when `JAI_UI_REPORT` names a file, the UI writes there what can be clicked and focused, as JSON,
// each time it settles after a change, and every few frames while it keeps changing. The file is replaced whole.
// `tools/gui_smoke` reads it. Unset, a frame costs one null check.
//
// The JSON (version 1) has `version`, `events` (input events applied since the start) and `windows`, each a
// `Report_Window` with its `widgets`, each a `Report_Widget`. `focus` is a widget id or "". Rectangles and points are
// in window pixels. The flags are "press", "focus", "text", "scroll", "context", "disabled", "close", "minimize" and
// "maximize".

#scope_module

Report_Files :: #import "File_Utilities";
Report_Env :: #import "internal/environment";

#if OS == .MACOS Report_Cocoa :: #import "internal/window/cocoa";

REPORT_VERSION :: 1;

// A program that changes on every frame never settles, so after this many such frames in a row the report is written
// as the last one was laid out.
REPORT_UNSETTLED_FRAMES :: 4;

Report_State :: struct {
    path: string; // owned
    scratch: string; // owned: written first, then renamed over `path`, so a reader never sees half a report
    written: string; // owned: the last report
    events: int; // input events applied since the start, so a reader can tell that an action has been seen
    unsettled: int; // frames in a row that left something waiting to change
}

Report_Widget :: struct {
    id: string; // the roles and labels from the window down to the widget; stable while the widget's neighbours are
    kind: string; // its `Node_Role`
    label: string;
    rect: [4] int; // x, y, width, height in window pixels
    point: [2] int; // where a click reaches it, in window pixels; -1, -1 when nowhere
    state: string; // "visible", "clipped" (no part is on show) or "covered" (something else takes the click)
    flags: [..] string; // "press", "focus", "text", "scroll", "context", "disabled", and the window control it is
}

Report_Window :: struct {
    handle: u64; // the system's id of the window: an X11 window, an HWND or an NSWindow's window number; 0 headless
    width: int; // pixels
    height: int;
    focus: string; // the id of the widget with keyboard focus, or ""
    widgets: [..] Report_Widget;
}

Report :: struct {
    version: int;
    events: int;
    windows: [..] Report_Window;
}

// Called by `mount`: the first window's UI starts reporting when the variable names a file.
start_report :: (ui: *UI_State) {
    if ui.owner || ui.report return;

    path, _ := Report_Env.read_variable("JAI_UI_REPORT");
    if !path.count return;

    ui.report = New(Report_State);
    ui.report.path = copy_string(path);
    ui.report.scratch = sprint("%.tmp", path);
}

free_report :: (ui: *UI_State) {
    report := ui.report;
    if !report return;

    free(report.path.data);
    free(report.scratch.data);
    free(report.written.data);
    free(report);
    ui.report = null;
}

// Called at the end of `frame` for a UI that reports: write what is there once nothing is waiting to change, or keeps
// changing.
write_report_when_settled :: (ui: *UI_State) {
    owner := root_ui(ui);
    report := owner.report;

    busy := !settled(owner);

    for owner.windows if !it.closing && !settled(it.ui) busy = true;

    if busy {
        report.unsettled += 1;
        if report.unsettled < REPORT_UNSETTLED_FRAMES return;
    }

    report.unsettled = 0;

    json := Json.to_json(describe_ui(owner));

    defer free(json.data);

    if json == report.written return;

    if !write_entire_file(report.scratch, json) return;

    // Not `file_move`: on Windows that refuses to overwrite, so only the first report would ever be seen.
    if !Report_Files.atomic_file_replace_or_just_rename_if_destination_file_does_not_exist(report.scratch, report.path) return;

    free(report.written.data);
    report.written = copy_string(json);
}

// Every window of the UI, in temporary storage.
describe_ui :: (owner: *UI_State) -> Report {
    result: Report;

    result.version = REPORT_VERSION;
    result.events = owner.report.events;
    result.windows.allocator = temp;

    if !owner.windows.count {
        array_add(*result.windows, describe_window(owner, 0, 1, "main"));
        return result;
    }

    for owner.windows {
        if it.closing continue;

        prefix := ifx it.ui == owner then "main" else tprint("window %", it.id.id);

        array_add(*result.windows, describe_window(it.ui, system_window(cast(u64) it.native), it.scale, prefix));
    }

    return result;
}

#scope_file

// The number other programs know the window by.
system_window :: (native: u64) -> u64 {
    #if OS == .MACOS return Report_Cocoa.result_message(cast(*void) native, "windowNumber", u64);
    else return native;
}

settled :: (ui: *UI_State) -> bool {
    if ui.animating.count || ui.input.events.count || ui.layout_pending || ui.paint_pending return false;

    return !ui.initialized || !pending(reactive_of(ui));
}

Report_Walk :: struct {
    ui: *UI_State;
    pixels: float; // per point
    ids: Table(string, int); // how many widgets have had each id
    window: *Report_Window;
}

describe_window :: (ui: *UI_State, handle: u64, scale: float, prefix: string) -> Report_Window {
    window: Report_Window;
    walk: Report_Walk;

    walk.ui = ui;
    walk.pixels = scale * ui.zoom;
    walk.ids.allocator = temp;
    walk.window = *window;

    window.handle = handle;
    window.width = cast(int) round_half_up(ui.size.x * walk.pixels);
    window.height = cast(int) round_half_up(ui.size.y * walk.pixels);
    window.widgets.allocator = temp;

    if ui.root report_children(*walk, ui.root, prefix);
    if ui.overlay_root report_children(*walk, ui.overlay_root, tprint("%/popup", prefix));

    return window;
}

// The children of `node`, with fragments looked through.
collect_children :: (node: *Node, into: *[..] *Node) {
    for node.children {
        if it.kind == .FRAGMENT collect_children(it, into);
        else array_add(into, it);
    }
}

report_children :: (walk: *Report_Walk, node: *Node, path: string) {
    children: [..] *Node;
    children.allocator = temp;
    collect_children(node, *children);

    alike: Table(string, int);
    alike.allocator = temp;

    for child: children {
        label := report_label(child);
        // A plain group only arranges its children: leaving it out keeps the ids short and unchanged by a new wrapper.
        below := path;

        if child.role != .GROUP || child.label.count {
            name := ifx label.count then tprint("% '%'", child.role, label) else tprint("%", child.role);
            seen := table_find_pointer(*alike, name);
            index := 0;

            if seen {
                seen.* += 1;
                index = seen.*;
            } else {
                table_add(*alike, name, 0);
            }

            below = ifx index then tprint("%/% #%", path, name, index + 1) else tprint("%/%", path, name);
        }

        if reported(child) report_widget(walk, child, below, label);

        report_children(walk, child, below);
    }
}

presses :: (node: *Node) -> bool {
    return node.pointer && (node.on_click.proc != null || node.on_double_click.proc != null || node.on_input.proc != null || node.drag_source != null);
}

reported :: (node: *Node) -> bool {
    return node.disabled || node.focusable || node.scrolls || presses(node);
}

REPORT_LABEL_BYTES :: 48;

// What a person would call the widget: its label, its text, its tooltip or the first text inside it.
report_label :: (node: *Node) -> string {
    text := node.label;

    if !text.count text = node.text;
    if !text.count text = node.tooltip;
    if !text.count && (node.role == .BUTTON || node.role == .MENU_ITEM || node.role == .LIST_ITEM || node.role == .TREE_ITEM || node.role == .TAB || node.role == .COMBO_BOX) text = first_text(node);

    return clipped_text(text);
}

first_text :: (node: *Node) -> string {
    for node.children {
        if it.kind == .TEXT && it.text.count return it.text;

        found := first_text(it);
        if found.count return found;
    }

    return "";
}

// At most `REPORT_LABEL_BYTES` of `text`, ending between characters.
clipped_text :: (text: string) -> string {
    if text.count <= REPORT_LABEL_BYTES return text;

    end := REPORT_LABEL_BYTES;

    while end > 0 && (text[end] & 0xC0) == 0x80 end -= 1;

    return .{ end, text.data };
}

report_widget :: (walk: *Report_Walk, node: *Node, path: string, label: string) {
    ui := walk.ui;
    widget: Report_Widget;

    widget.id = path;

    // Two groups left out of the path can hold widgets of the same name.
    seen := table_find_pointer(*walk.ids, path);

    if seen {
        seen.* += 1;
        widget.id = tprint("% ~%", path, seen.*);
    } else {
        table_add(*walk.ids, path, 1);
    }

    widget.kind = tprint("%", node.role);
    widget.label = label;
    widget.rect = .[pixel(walk, node.rect.x), pixel(walk, node.rect.y), pixel(walk, node.rect.w), pixel(walk, node.rect.h)];
    widget.point = .[-1, -1];
    widget.flags.allocator = temp;

    if presses(node) array_add(*widget.flags, "press");
    if node.focusable array_add(*widget.flags, "focus");
    if node.role == .TEXT_FIELD || node.role == .TEXT_EDITOR array_add(*widget.flags, "text");
    if node.scrolls array_add(*widget.flags, "scroll");
    if node.all_buttons array_add(*widget.flags, "context");
    if node.disabled array_add(*widget.flags, "disabled");

    if node.window_hit == {
        case .MINIMIZE;
            array_add(*widget.flags, "minimize");
        case .MAXIMIZE;
            array_add(*widget.flags, "maximize");
        case .CLOSE;
            array_add(*widget.flags, "close");
        case; // the content, the caption and the resize edges are no control
    }

    shown := intersect(intersect(node.rect, node.clip), .{ 0, 0, ui.size.x, ui.size.y });

    if shown.w < 1 || shown.h < 1 {
        widget.state = "clipped";
    } else {
        point, reached := reach(ui, node, shown);

        if reached {
            widget.state = "visible";
            widget.point = .[pixel(walk, point.x), pixel(walk, point.y)];
        } else {
            widget.state = "covered";
        }
    }

    if ui.focus == node walk.window.focus = widget.id;

    array_add(*walk.window.widgets, widget);
}

pixel :: (walk: *Report_Walk, points: float) -> int {
    return cast(int) floor(points * walk.pixels);
}

// The points tried for a place where the pointer reaches a widget, as fractions of its visible part: the middle first.
REACH_X :: float.[0.5, 0.25, 0.75, 0.5, 0.5, 0.08, 0.92, 0.08, 0.92];
REACH_Y :: float.[0.5, 0.5, 0.5, 0.25, 0.75, 0.2, 0.2, 0.8, 0.8];

reach :: (ui: *UI_State, node: *Node, shown: UI_Rect) -> Vec2, bool {
    if behind_popup(ui, node) return .{}, false;

    for fraction: REACH_X {
        point := Vec2.{ shown.x + shown.w * fraction, shown.y + shown.h * REACH_Y[it_index] };
        hit := hit_test(ui, point.x, point.y);

        // A widget that takes no pointer (a disabled one) is reached when what is hit holds it.
        if node.pointer {
            if hit == node return point, true;
        } else if !hit || inside(node, hit) {
            return point, true;
        }
    }

    return .{}, false;
}

inside :: (node: *Node, container: *Node) -> bool {
    while node && node != container node = node.parent;

    return node != null;
}

// Whether an open popup takes the click meant for `node`, as `overlay_mouse_down` decides it.
behind_popup :: (ui: *UI_State, node: *Node) -> bool {
    blocked := false;

    for ui.overlays {
        if it.closing || (it.kind != .POPUP && it.kind != .MENU) continue;
        if inside(node, it.node) return false;
        if it.keeps_open_over && inside(node, it.keeps_open_over) return false;
        if it.options.dismiss_outside && !it.options.click_through blocked = true;
    }

    return blocked;
}
