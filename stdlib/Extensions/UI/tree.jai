// The retained widget tree and the frame cycle.
//
// A widget is declared once, by a call in the app's build procedure or in a branch of `show` or
// `each`. Its node lives until the scope it was made in is disposed. After that only bindings
// (`bind`, `label(data, proc)`) and tracked paint and measure procedures run again, when a signal they
// read changes. See docs/extensions/ui-reactive.md.

// How a node lays out and paints.
Node_Kind :: enum u8 {
    CONTAINER; // lays out children
    TEXT; // one line of text
    LEAF; // a size and a custom `paint`
    FRAGMENT; // no layout of its own: its children belong to the nearest container above it
}

// A procedure that records a node's drawing. It runs with signal tracking on: a signal it reads
// makes the node paint again when the signal changes. It may use `draw_rect` and the other draw
// procedures.
Paint_Proc :: #type (ui: *UI_State, node: *Node);

// A procedure that gives a LEAF's natural size. It runs with tracking on: a signal it reads makes
// the leaf measure again when the signal changes.
Measure_Proc :: #type (ui: *UI_State, node: *Node) -> Vec2;

// A procedure and the data it is called with. Make one with `handler`.
Handler :: struct {
    proc: (data: *void);
    data: *void;
}

// A handler for the input events routed to a node: keys, text, composition and commands while the
// node is focused, and mouse events while it is pressed. Wheel scrolls under the pointer reach it
// only when the node sets `takes_wheel`; otherwise they scroll the nearest scroll area around it.
Input_Handler :: struct {
    proc: (data: *void, ui: *UI_State, node: *Node, event: Input_Event);
    data: *void;
}

// A `Handler` that calls `proc(data)`.
//
// - data: passed to `proc`. It must outlive the node the handler is given to; `scoped_new` makes
//   data that does.
// - proc: what to run.
//
// ```jai
// count := 0;
// bump := handler(*count, (n: *int) {
//     n.* += 1;
// });
// bump.proc(bump.data);
// assert(count == 1);
// ```
handler :: (data: *$D, proc: (*D)) -> Handler {
    return .{ cast((data: *void)) proc, data };
}

// A handler for keys and commands before the focused node sees them: global shortcuts. It returns
// true when it used the event, which then goes no further. Set `ui.on_key` to install one.
//
// ```jai
// ui := headless();
// defer free(*ui);
// seen := 0;
// ui.on_key = .{ (data: *void, ui: *UI_State, event: Input_Event) -> bool {
//     (cast(*int) data).* += 1;
//     return true;
// }, *seen };
// send_text(*ui, "x");
// frame(*ui);
// assert(seen == 1);
// ```
Key_Handler :: struct {
    proc: (data: *void, ui: *UI_State, event: Input_Event) -> bool;
    data: *void;
}

// What the pointer and keyboard are doing to a node. It is a signal on the node: read it inside a
// `bind` or a paint procedure and the node updates when it changes.
Interaction :: struct {
    hovered: bool;
    pressed: bool; // the primary button is down on it
    focused: bool;
    focus_visible: bool; // focused, and by the keyboard: widgets draw a focus ring
    hover_t: float; // 0 to 1: `hovered` eased over `transition_seconds`, for widgets that fade
    press_t: float;
    focus_t: float;
}

// One widget in the tree. App code gets one from each widget procedure and passes it to the
// setters; the library fills in the rest.
Node :: struct {
    id: u64;
    ui: *UI_State;
    parent: *Node;
    children: [..] *Node;
    layout_children: [..] *Node; // `children` with fragments replaced by their children
    layout_children_stale: bool;

    kind: Node_Kind;
    role: Node_Role;
    axis: Layout_Axis;
    style: Node_Style;
    text: string; // owned: set with `set_text`
    text_style: Text_Style;
    wrap_width: float; // a TEXT node breaks its text into lines no wider than this; 0: one line
    no_elide: bool; // a TEXT node draws all of its text, even past its cell, instead of ending in "…"
    tooltip: string; // owned: set with `tooltip`; shown after the pointer rests on the node
    label: string; // owned: names the widget to tests and a later accessibility export
    value: string; // owned: the widget's current value, for the same
    focusable: bool;
    animated: bool; // its hover, press and focus ease in and out; see `UI_State.transition_seconds`
    animating: bool; // queued in `UI_State.animating`
    pointer: bool; // takes mouse input (hover, press)
    disabled: bool; // shown, but it does nothing: a button or menu row with `enabled = false`
    wants_hover: bool; // its `on_input` also sees pointer moves while no button is held
    all_buttons: bool; // its `on_input` also sees the right and middle buttons
    wants_key_up: bool; // its `on_input` also sees keys let go
    scrolls: bool; // a scroll container
    bars: *[2] Scrollbar; // a scroll container's scrollbars, vertical then horizontal; their state, not their size
    line_height: float; // points one line of its content takes, which a mouse wheel notch scrolls three of; 0: a line of the interface font
    list: *Virtual; // set on a `virtual_list`: the rows it builds and where they go
    cursor: Cursor_Kind;
    title_inset: bool; // the leading inset of a title bar row, measured from `UI_State.title_insets`
    window_hit: Window_Hit; // what the system sees here in a window with its own title bar: CAPTION drags, MINIMIZE, MAXIMIZE and CLOSE mark the buttons
    paint: Paint_Proc;
    measure: Measure_Proc;
    paint_data: *void; // lives as long as the node: `scoped_new` makes it
    paint_size: Vec2; // natural size of a LEAF without a `measure`
    on_click: Handler;
    on_double_click: Handler;
    on_input: Input_Handler;
    takes_wheel: bool; // `on_input` gets wheel scrolls itself (a canvas that zooms, a text box that scrolls)
    interaction: Signal(Interaction);

    // Computed by layout.
    natural: Vec2;
    rect: UI_Rect;
    clip: UI_Rect; // the visible part, after the clips of ancestors
    content: Vec2; // size of a scroll container's content
    scroll_x: float;
    scroll_y: float;
    split_min: float; // a split's limits on its first pane; see `first_pane_size`
    split_max: float;
    split_ratio: float; // a split of two panes and a divider that share the room in this proportion: the first pane's share (0: not proportional)
    split_second_fixed: bool; // a split: the second pane keeps its size and the first takes the rest
    split_floor: float; // a split: the smallest its flexible side goes
    split_give: float; // a split: what the fixed sides inside its flexible side can still give up

    // What needs doing again.
    measure_dirty: bool; // this node's own size inputs changed
    sub_measure: bool; // a descendant needs measuring
    arrange_dirty: bool; // this node's children need placing
    sub_arrange: bool; // a descendant needs placing

    // The children of this node (fragments looked through) that are, or have a descendant that is,
    // dirty, so layout visits those and no others. A child is in the list of the node `queued_*_in`.
    pending_measure: [..] *Node;
    pending_arrange: [..] *Node;
    queued_measure_in: *Node;
    queued_arrange_in: *Node;
    paint_dirty: bool;
    warned_zero_size: bool;

    drag_source: *Drag_Source; // set by `drag_source`
    drop_target: *Drop_Target; // set by `drop_target`
    placement: Popup_Placement; // a child of the overlay layer is placed by this instead of by layout
    anchor: UI_Rect; // what `placement` is relative to

    cmds: [..] Draw_Cmd; // this node's own drawing, in absolute points
    cmd_start: int; // where those commands sit in the frame's display list
    placed_len: int; // how many of them the list holds
    edge_cmds: [..] Draw_Cmd; // the outline of a clipping node, drawn after its children so they cannot cover it
    paint_watch: *Watch;
    measure_watch: *Watch;
}

// What a frame did, counted since the last `reset_stats`. Tests assert on these; they count work,
// not time.
Frame_Stats :: struct {
    computations: int; // memo and effect runs
    nodes_created: int;
    nodes_destroyed: int;
    nodes_measured: int; // nodes whose natural size was computed again
    nodes_arranged: int; // nodes that placed their children again
    nodes_painted: int; // nodes that recorded their drawing again
    frames_drawn: int; // frames that produced a new display list
    layout_visits: int; // nodes looked at by measure and arrange, whether or not they had work
    nodes_assembled: int; // nodes visited to put the whole display list together again
    commands_written: int; // display commands written into the frame's list
}

// All the state of one UI: its tree, fonts, input and display list. Create one with `headless` or
// let `run_app` make it. It must not move once `mount` or `frame` has been called on it.
//
// ```jai
// ui := headless(.{ width = 640, height = 480 });
// defer free(*ui);
// assert(ui.size.x == 640);
// ```
UI_State :: struct {
    title_insets: Title_Insets; // space the system's window controls take in a window with `Title_Bar.INTEGRATED`; zero otherwise
    applied_cursor: Cursor_Kind; // the shape last sent to `hooks.set_cursor`
    native_window: Window_Type; // valid only during run_app; zero for headless UIs
    vsync := true; // the windows wait for the display before showing a frame; see `set_vsync`
    ime_active: bool;
    window_blurred: bool; // the window does not have the system's keyboard focus
    ime_rect: UI_Rect; // focused editable caret in logical window points
    text: Text_System;
    text_pool: Small_Pool; // where the text system's shaped runs live
    reactive: Reactive;
    theme_value: Theme; // the theme until the UI is first made current
    theme_cell: Signal(Theme);
    initialized: bool;
    root: *Node;
    overlay_root: *Node; // the layer drawn above `root` and hit first: popups, menus, tooltips
    overlays: [..] *Overlay; // the open ones, the newest last
    next_overlay: u64;
    transition_seconds: float = 0.12; // how long hover, press and focus take to ease; 0 makes them instant
    anim_time: float64; // `now` at the last step of the animations
    animating: [..] *Node; // nodes whose `hover_t`, `press_t` or `focus_t` have not reached their target
    keyboard_mode: bool; // the last input was a key: focused widgets show their ring
    tooltip: Tooltip_State;
    drag: Drag_State;
    stack: [..] *Node; // the containers being built, innermost last
    next_id: u64;
    size: Vec2; // logical window size: the window's points divided by `zoom`
    zoom: float = 1; // the zoom of every window of this UI; see `set_zoom`
    input: Input_State;
    draw: Draw_List; // the display list of the last frame that drew
    sink: *[..] Draw_Cmd; // where `draw_rect` and the others record
    local_clips: [..] UI_Rect;
    stats: Frame_Stats;

    // Interaction.
    hover: *Node;
    pressed: *Node;
    focus: *Node;
    other_pressed: *Node; // the node a right or middle button went down on, until it comes up
    other_button: Mouse_Button;
    pressed_button: Mouse_Button;
    click_count: int;
    last_click_time: float64;
    last_input_time: float64; // on the first window's UI: `now` when input was last applied to any window; 0 before
    last_click_x: float;
    last_click_y: float;
    now: float64; // seconds, set by the platform loop

    // Pending work.
    layout_pending: bool;
    paint_pending: bool;
    draw_stale: bool; // nodes came, went or moved in the tree, or the window changed: the display list must be put together again
    draw_size: Vec2; // the window size the display list was made for
    dirty_paint: [..] *Node;
    timers: [..] *Timer;
    timers_armed: u64; // how many `after` has made, which numbers each
    virtuals: [..] *Node; // the `virtual_list`s, which build their rows during layout
    bar_live: [..] *Node; // scroll containers whose scrollbar is showing or fading, drawn again every few frames
    bar_due: float64; // when they are next drawn again
    bar_hot: *Node; // the container whose scrollbar the pointer is on
    bar_drag: *Node; // the container whose thumb is held
    layout_hooks: [..] Handler; // called after every layout, to fix what depends on the rectangles laid out
    gpu_views: [..] *Node; // the `gpu_view` panes, which are told their size after layout
    quit: bool;
    hooks: UI_Hooks;
    on_key: Key_Handler; // sees key, text and command events first; see `Key_Handler`
    outers: [PUSH_DEPTH] *UI_State; // what was current at each `push_ui`, innermost last
    pushed: int;

    // Windows. A UI is one window; `open_window` makes more, each its own `UI_State` with its own
    // tree, size, scale, input and display list, sharing this one's reactive graph, theme and GPU.
    window: *UI_Window; // this UI's own window (null until windows are first asked about)
    owner: *UI_State; // the UI that opened this window; null for the first one
    windows: [..] *UI_Window; // every window, the first one included; kept by the first UI only
    next_window: s64;
    gpu: *Gpu; // shared by the windows' renderers while `run_app` runs
    live: bool; // `run_app` is running, so new windows are OS windows
    system_fonts: bool; // new windows load the platform's fonts instead of synthetic ones
    report: *Report_State; // the widget report, when `JAI_UI_REPORT` names a file; see report.jai
}

// Platform services the library needs but does not own, set by `run_app`. Tests leave them null.
//
// ```jai
// ui := headless();
// defer free(*ui);
// ui.hooks.clipboard_get = () -> string {
//     return "from the hook";
// };
// assert(ui.hooks.clipboard_get() == "from the hook");
// ```
UI_Hooks :: struct {
    clipboard_get: () -> string;
    clipboard_set: (text: string);
    window_action: (window: Window_Type, action: Window_Action); // minimizes, maximizes or closes the window
    set_cursor: (window: Window_Type, kind: Cursor_Kind); // shows the shape over `window`; called only when the wanted shape changes
    create_window: (width: int, height: int, title: string, x: int, y: int) -> Window_Type; // makes the OS window for `open_window`
    close_renderer: (renderer: *Renderer); // releases a window's renderer; reached through the hook so a program with no GPU never links the renderer
    set_renderer_vsync: (renderer: *Renderer, on: bool);
}

// The mouse cursor shapes widgets ask for.
Cursor_Kind :: enum u8 {
    ARROW;
    TEXT;
    RESIZE_HORIZONTAL;
    RESIZE_VERTICAL;
    HAND;
}

#add_context ui: *UI_State;

// The UI being built (`context.ui`).
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// assert(current_ui() == *ui);
// pop_ui();
// ```
current_ui :: () -> *UI_State {
    return context.ui;
}

// Release everything a UI owns: every node, signal, effect and timer made under it.
//
// - ui: the UI to release. It is reset to empty.
//
// ```jai
// ui := headless();
// free(*ui);
// ```
free :: (ui: *UI_State) {
    // The other windows first: their nodes live in this UI's reactive graph.
    if !ui.owner {
        while ui.windows.count > 1 release_window(ui, ui.windows[ui.windows.count - 1]);
        if ui.windows.count release_window_record(ui.windows[0]);
        array_free(ui.windows);
        ui.windows.count = 0; // cleanups below may still ask after a window
    }

    if ui.initialized && !ui.owner {
        push_ui(ui);
        dispose_cell(*ui.theme_cell);
        free(*ui.reactive);
        pop_ui();
    }

    free_report(ui);
    free_drag(ui);
    free_overlays(ui);
    array_free(ui.animating);
    array_free(ui.timers);
    array_free(ui.virtuals);
    array_free(ui.bar_live);
    array_free(ui.stack);
    array_free(ui.dirty_paint);
    array_free(ui.local_clips);
    free(*ui.text);
    pool_release(*ui.text_pool);
    free(*ui.draw);
    free_input(*ui.input);
    array_free(ui.gpu_views);
    array_free(ui.layout_hooks);
    outers := ui.outers;
    pushed := ui.pushed;

    ui.* = .{};
    ui.outers = outers;
    ui.pushed = pushed;
}

// Release a UI that was allocated with `New`: everything `free` releases, then the block itself.
//
// - ui: the UI to release. It must not be used afterwards.
//
// ```jai
// ui := New(UI_State);
// ui.* = headless();
// release(ui);
// ```
release :: (ui: *UI_State) {
    free(ui);
    free(cast(*void) ui);
}

// Make `ui` the current UI for the code that follows: its reactive graph receives new signals and
// its tree new widgets. `frame` and `mount` do this themselves.
//
// - ui: the UI to make current.
//
// ```jai
// first := headless();
// second := headless();
// defer free(*first);
// defer free(*second);
//
// push_ui(*first);
// push_ui(*second);
// assert(current_ui() == *second);
// pop_ui();
// assert(current_ui() == *first);
// pop_ui();
// ```
push_ui :: (ui: *UI_State) {
    assert(ui.pushed < PUSH_DEPTH, "push_ui is nested too deeply");
    ui.outers[ui.pushed] = context.ui;
    ui.pushed += 1;
    context.ui = ui;
    push_reactive(reactive_of(ui));

    if !ui.initialized {
        ui.initialized = true;
        // The UI stays put from here on, so its pool can be handed out.
        if !ui.text.run_allocator.proc ui.text.run_allocator = pool_allocator(*ui.text_pool);
        if !ui.owner embed_signal(*ui.theme_cell, *ui.reactive, ui.theme_value);

        root := create_node(ui, .CONTAINER, .GROUP, .{});
        root.axis = .STACK;
        ui.root = root;
        array_add(*ui.stack, root);

        overlay_root := create_node(ui, .CONTAINER, .GROUP, .{});
        overlay_root.axis = .STACK;
        ui.overlay_root = overlay_root;
    }
}

// Restore the UI that was current before the matching `push_ui`.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// pop_ui();
// ```
pop_ui :: () {
    pop_reactive();
    ui := context.ui;
    ui.pushed -= 1;
    context.ui = ui.outers[ui.pushed];
}

// Build the app's widgets: run `build(app)` once, inside the UI's root scope. Everything it makes
// lives until `free(*ui)`, or until the branch of `show` or `each` that it is in is disposed.
//
// - ui: the UI to build into.
// - app: your app state, passed to `build`. It must outlive the UI.
// - build: declares the widgets and the signals they read.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     label("hello");
// });
// frame(*ui);
// assert(find_role(*ui, .TEXT).text == "hello");
// ```
mount :: (ui: *UI_State, app: *$T, build: (app: *T)) {
    push_ui(ui);
    defer pop_ui();

    start_report(ui);

    // A window opened by `open_window` owns what its widgets make, so that closing it frees them.
    if ui.window && ui.window.scope push_scope(ui.window.scope);

    defer if ui.window && ui.window.scope pop_scope();

    build(app);
}

// Run one frame: apply queued input, run due timers, run the effects that signals made stale, then
// lay out and paint what changed. A frame where nothing changed does none of that work. Returns
// whether the display list changed, which is whether the window needs presenting again.
//
// - ui: the UI to run the frame on.
//
// ```jai
// ui := headless(.{ width = 320, height = 200 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     button("Add");
// });
// assert(frame(*ui));
// assert(!frame(*ui)); // nothing changed
// ```
frame :: (ui: *UI_State) -> bool {
    push_ui(ui);
    defer pop_ui();

    process_input(ui);
    run_timers(ui);
    update_scrollbars(ui);
    update_tooltip(ui);
    update_animations(ui);
    update_overlays(ui);
    flush(reactive_of(ui));
    update_overlays(ui);

    // The glyph atlas started over, so every recorded glyph points at the wrong place.
    if reset_atlas_if_full(*ui.text) {
        invalidate_all_paint(ui.root);
        if ui.overlay_root invalidate_all_paint(ui.overlay_root);
    }

    layout_tree(ui);
    for ui.layout_hooks it.proc(it.data);

    report_gpu_view_sizes(ui);
    drew := paint_tree(ui);

    finish_input(ui);
    ui.stats.computations = reactive_of(ui).computations;

    if root_ui(ui).report write_report_when_settled(ui);

    return drew;
}

// Whether `frame` has work to do: queued input, a stale effect, a node waiting to be laid out or
// painted, or a timer that is due.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     label("x");
// });
// assert(needs_frame(*ui));
// frame(*ui);
// assert(!needs_frame(*ui));
// ```
needs_frame :: (ui: *UI_State) -> bool {
    if ui.animating.count > 0 || ui.input.events.count > 0 || ui.layout_pending || ui.paint_pending || ui.text.atlas.full return true;
    if ui.initialized && pending(reactive_of(ui)) return true;

    wake := next_wake(ui);
    return wake > 0 && ui.now >= wake;
}

// The time of the earliest timer, or 0 when there is none.
next_wake :: (ui: *UI_State) -> float64 {
    wake: float64;

    for ui.timers {
        if wake == 0 || it.due < wake wake = it.due;
    }

    due := tooltip_due(ui);
    if due > 0 && (wake == 0 || due < wake) wake = due;
    if ui.bar_live.count && (wake == 0 || ui.bar_due < wake) wake = ui.bar_due;

    return wake;
}

// Zero the counters in `ui.stats`.
reset_stats :: (ui: *UI_State) {
    ui.stats = .{};
    reactive_of(ui).computations = 0;
}

// Run `handler` once the UI's clock has passed `seconds` from now. The timer is cancelled when the
// scope it was made in is disposed. It runs from `frame`, so set `ui.now` to move a headless
// clock.
//
// - seconds: how long to wait.
// - handler: what to run.
//
// A delay of 0 means the next frame, so a handler that re-arms itself runs once a frame.
//
// ```jai
// ui := headless();
// defer free(*ui);
// fired := false;
// mount(*ui, *fired, (f: *bool) {
//     after(1.0, handler(f, (f: *bool) {
//         f.* = true;
//     }));
// });
// ui.now = 0.5;
// frame(*ui);
// assert(!fired);
// ui.now = 1.5;
// frame(*ui);
// assert(fired);
// ```
after :: (seconds: float64, handler: Handler) {
    ui := context.ui;
    timer := New(Timer);
    timer.due = ui.now + seconds;
    timer.handler = handler;
    timer.ui = ui;
    ui.timers_armed += 1;
    timer.serial = ui.timers_armed;
    timer.owner = owner_of(context.reactive);
    array_add(*ui.timers, timer);

    erased: *void = timer;

    on_cleanup(erased, (data: *void) {
        timer := cast(*Timer) data;
        cancel_timer(timer.ui, timer);
        free(timer);
    });
}

// The frame's current time in seconds.
ui_time :: () -> float64 {
    return context.ui.now;
}

// Declare a widget: make its node, as the next child of the open container, and return it. It is
// destroyed when the scope that is current now is disposed. This is what the library's own widgets
// use; a custom widget calls it too.
//
// - kind: whether the node is text, a leaf with a paint callback, a container or a fragment.
// - role: what the widget is.
// - style: layout and paint options.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// node := widget(.LEAF, .CUSTOM, .{ width = 40, height = 20 });
// node.paint_size = .{ 40, 20 };
// pop_ui();
// assert(node.kind == .LEAF);
// ```
widget :: (kind: Node_Kind, role: Node_Role, style: Node_Style) -> *Node {
    ui := context.ui;
    parent := ui.stack[ui.stack.count - 1];
    node := create_node(ui, kind, role, style);

    node.parent = parent;
    array_add(*parent.children, node);
    touch_structure(parent);

    // It was made before it had a parent, so no container knows yet that it waits to be measured.
    invalidate_measure(node);

    return node;
}

// Open a container as the current parent; `end_container` closes it. Containers written with `for`
// do both.
//
// - axis: which way the children are laid out.
// - role: what the container is.
// - style: layout and paint options.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// begin_container(.VERTICAL, .GROUP, .{ gap = 4 });
// label("inside");
// end_container(*ui);
// pop_ui();
// assert(find_role(*ui, .TEXT).text == "inside");
// ```
begin_container :: (axis: Layout_Axis, role: Node_Role, style: Node_Style) -> *Node {
    node := widget(.CONTAINER, role, style);
    node.axis = axis;
    array_add(*context.ui.stack, node);
    return node;
}

// Close the innermost open container.
//
// - ui: the UI whose innermost container to close. The root is never closed.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// begin_container(.HORIZONTAL, .GROUP, .{});
// end_container(*ui);
// pop_ui();
// ```
end_container :: (ui: *UI_State) {
    if ui.stack.count > 1 pop(*ui.stack);
}

// Replace the node's text. Equal text does nothing; otherwise the node measures and paints again.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// node := label("one");
// set_text(node, "two");
// pop_ui();
// assert(node.text == "two");
// ```
set_text :: (node: *Node, text: string) {
    if node.text == text return;

    replace_string(node, *node.text, text);
    invalidate_measure(node);
    invalidate_paint(node);
}

// Replace the node's label, which names it to tests and a later accessibility export.
set_label :: (node: *Node, label: string) {
    replace_string(node, *node.label, label);
}

// Replace the node's value, for the same.
set_value :: (node: *Node, value: string) {
    replace_string(node, *node.value, value);
}

// Replace the node's style. What changed decides the work: size, spacing and alignment fields
// measure and place again; colours, border and radius paint again.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// node := label("x");
// style := node.style;
// style.background = rgb(10, 20, 30);
// set_style(node, style);
// pop_ui();
// assert(node.style.background == rgb(10, 20, 30));
// ```
set_style :: (node: *Node, style: Node_Style) {
    old := node.style;

    if memcmp(*old, *style, size_of(Node_Style)) == 0 return;

    node.style = style;

    // jailint: allow(float_equality): any change of opacity redraws what is below
    if old.opacity != style.opacity node.ui.draw_stale = true;

    if layout_changed(old, style) {
        invalidate_measure(node);
        mark_arrange(node);
    }

    invalidate_paint(node);
}

// Replace the node's text style. A different font or size measures again; a different colour only
// paints again.
set_text_style :: (node: *Node, style: Text_Style) {
    old := node.text_style;

    if memcmp(*old, *style, size_of(Text_Style)) == 0 return;

    node.text_style = style;

    // jailint: allow(float_equality): any change to the size, however small, needs a new measure
    if old.font != style.font || old.size != style.size invalidate_measure(node);

    invalidate_paint(node);
}

// The node's pointer and keyboard state. Read it inside a `bind` or a paint procedure.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     button("OK");
// });
// frame(*ui);
// click(*ui, find_label(*ui, "OK"));
// frame(*ui);
// assert(interaction_of(find_label(*ui, "OK")).focused);
// ```
interaction_of :: (node: *Node) -> Interaction {
    return get(*node.interaction);
}

// Give keyboard focus to `node`.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     button("OK");
// });
// frame(*ui);
// focus_node(*ui, find_label(*ui, "OK"));
// assert(ui.focus == find_label(*ui, "OK"));
// ```
focus_node :: (ui: *UI_State, node: *Node) {
    set_focus(ui, node);
}

// A handler waiting to run once `due` passes, made by `after`. Its owner's scope releases it.
Timer :: struct {
    due: float64;
    handler: Handler;
    ui: *UI_State;
    owner: *Cell;
    serial: u64;
}

#scope_module

// The reactive graph `ui` lives in: its own, or the first window's when it was opened by `open_window`.
reactive_of :: (ui: *UI_State) -> *Reactive {
    if ui.owner return reactive_of(ui.owner);
    return *ui.reactive;
}

// The UI that opened the windows `ui` is one of (`ui` itself for the first window).
root_ui :: (ui: *UI_State) -> *UI_State {
    while ui.owner ui = ui.owner;
    return ui;
}

create_node :: (ui: *UI_State, kind: Node_Kind, role: Node_Role, style: Node_Style) -> *Node {
    node := pool_new(*reactive_of(ui).pool, Node);

    allocator := pool_allocator(*reactive_of(ui).pool);

    node.children.allocator = allocator;
    node.layout_children.allocator = allocator;
    node.cmds.allocator = allocator;
    node.edge_cmds.allocator = allocator;
    node.pending_measure.allocator = allocator;
    node.pending_arrange.allocator = allocator;

    ui.next_id += 1;
    node.id = ui.next_id;
    node.ui = ui;
    node.kind = kind;
    node.role = role;
    node.style = style;
    node.axis = .VERTICAL;
    node.measure_dirty = true;
    node.layout_children_stale = true;

    embed_signal(*node.interaction, reactive_of(ui), .{});

    ui.stats.nodes_created += 1;
    invalidate_measure(node);
    invalidate_paint(node);
    ui.draw_stale = true;

    erased: *void = node;

    on_cleanup(erased, (data: *void) {
        destroy_node(cast(*Node) data);
    });

    return node;
}

destroy_node :: (node: *Node) {
    ui := node.ui;

    if node.parent {
        remove_value(*node.parent.children, node);
        touch_structure(node.parent);
    }

    for child: node.children child.parent = null;

    if ui.hover == node ui.hover = null;
    if ui.pressed == node ui.pressed = null;
    if ui.other_pressed == node ui.other_pressed = null;

    if ui.focus == node {
        ui.focus = null;
        ui.ime_active = false; // no FOCUS_LOST reaches a node that is going
    }

    // Its tooltip goes too: the popup reads the node's text.
    if ui.tooltip.node == node {
        ui.tooltip.node = null;
        hide_tooltip(ui);
    }

    drag_forget(ui, node);
    if node.animating remove_value(*ui.animating, node);

    if node.paint_dirty remove_value(*ui.dirty_paint, node);

    leave_layout_queues(node);

    if node.paint_watch dispose_cell(node.paint_watch);
    if node.measure_watch dispose_cell(node.measure_watch);

    dispose_cell(*node.interaction);

    pool_free(node.text.data);
    pool_free(node.tooltip.data);
    pool_free(node.label.data);
    pool_free(node.value.data);
    array_free(node.children);
    array_free(node.layout_children);
    array_free(node.cmds);
    array_free(node.edge_cmds);

    ui.stats.nodes_destroyed += 1;
    ui.draw_stale = true;

    if ui.overlay_root == node ui.overlay_root = null;

    if ui.root == node {
        ui.root = null;
        array_reset(*ui.stack);
    }

    pool_free(node);
}

invalidate_all_paint :: (node: *Node) {
    invalidate_paint(node);
    for node.children invalidate_all_paint(it);
}

remove_value :: (array: *[..] *Node, item: *Node) {
    for array.* {
        if it == item {
            array_ordered_remove_by_index(array, it_index);
            return;
        }
    }
}

// Keep a copy of `text` in `target`, a string of `node`'s, made from the pool the node came from.
replace_string :: (node: *Node, target: *string, text: string) {
    old := target.data;

    // The old block goes back after the copy: `text` may be a part of it.
    defer pool_free(old);

    if !text.count {
        target.* = .{};
        return;
    }

    data := cast(*u8) pool_take(*reactive_of(node.ui).pool, text.count);

    memcpy(data, text.data, text.count);
    target.* = .{ text.count, data };
}

layout_changed :: (a: Node_Style, b: Node_Style) -> bool {
    return a.gap != b.gap || a.padding != b.padding || a.padding_x != b.padding_x || a.padding_y != b.padding_y
        || a.grow != b.grow || a.width != b.width || a.height != b.height || a.min_width != b.min_width
        || a.min_height != b.min_height || a.align != b.align || a.justify != b.justify;
} @jailint_allow(float_equality) // any change to a style value, however small, needs a new layout

// The node's own size inputs changed: measure it, and what contains it, again.
invalidate_measure :: (node: *Node) {
    node.measure_dirty = true;
    node.ui.layout_pending = true;

    child := node;
    parent := layout_parent(child);

    while parent {
        parent.sub_measure = true;

        if child.kind != .FRAGMENT && !child.queued_measure_in {
            child.queued_measure_in = parent;
            array_add(*parent.pending_measure, child);
        }

        child = parent;
        parent = layout_parent(child);
    }
}

mark_arrange :: (node: *Node) {
    node.arrange_dirty = true;
    node.ui.layout_pending = true;

    child := node;
    parent := layout_parent(child);

    while parent {
        parent.sub_arrange = true;

        if child.kind != .FRAGMENT && !child.queued_arrange_in {
            child.queued_arrange_in = parent;
            array_add(*parent.pending_arrange, child);
        }

        child = parent;
        parent = layout_parent(child);
    }
}

// The container that lays `node` out: the nearest ancestor that is not a fragment.
layout_parent :: (node: *Node) -> *Node {
    parent := node.parent;

    while parent && parent.kind == .FRAGMENT parent = parent.parent;

    return parent;
}

// Take `node` out of the list it waits in, before it is freed; and let the children waiting in
// its own lists know they no longer wait anywhere.
leave_layout_queues :: (node: *Node) {
    if node.queued_measure_in {
        remove_pending(*node.queued_measure_in.pending_measure, node);
        node.queued_measure_in = null;
    }

    if node.queued_arrange_in {
        remove_pending(*node.queued_arrange_in.pending_arrange, node);
        node.queued_arrange_in = null;
    }

    for node.pending_measure it.queued_measure_in = null;
    for node.pending_arrange it.queued_arrange_in = null;

    array_free(node.pending_measure);
    array_free(node.pending_arrange);
}

// Remove `item`; the lists are unordered, and a node that was queued last leaves first.
remove_pending :: (list: *[..] *Node, item: *Node) {
    for < list.* {
        if it == item {
            list.*[it_index] = list.*[list.count - 1];
            list.count -= 1;
            return;
        }
    }
}

invalidate_paint :: (node: *Node) {
    if node.paint_dirty || node.kind == .FRAGMENT return;

    node.paint_dirty = true;
    node.ui.paint_pending = true;
    array_add(*node.ui.dirty_paint, node);
}

// Children were added, removed or reordered under `node`.
touch_structure :: (node: *Node) {
    node.ui.draw_stale = true;
    container := node;

    while container.kind == .FRAGMENT && container.parent {
        container.layout_children_stale = true;
        container = container.parent;
    }

    container.layout_children_stale = true;
    invalidate_measure(container);
    mark_arrange(container);
    invalidate_paint(container);
}

set_focus :: (ui: *UI_State, node: *Node) {
    if ui.focus == node return;

    // Also reached between frames: the signals set below, and the handler's, belong to this UI's graph.
    push_ui(ui);
    defer pop_ui();

    old := ui.focus;

    ui.focus = node;

    if old {
        interaction := peek(*old.interaction);
        interaction.focused = false;
        interaction.focus_visible = false;
        retarget(ui, old, *interaction);
        set(*old.interaction, interaction);

        if old.on_input.proc old.on_input.proc(old.on_input.data, ui, old, .{ kind = .FOCUS_LOST });
    }

    if node {
        interaction := peek(*node.interaction);
        interaction.focused = true;
        interaction.focus_visible = ui.keyboard_mode;
        retarget(ui, node, *interaction);
        set(*node.interaction, interaction);
    }
}

set_hover :: (ui: *UI_State, node: *Node) {
    if ui.hover == node return;

    old := ui.hover;

    ui.hover = node;

    if old {
        interaction := peek(*old.interaction);
        interaction.hovered = false;
        retarget(ui, old, *interaction);
        set(*old.interaction, interaction);
    }

    if node {
        interaction := peek(*node.interaction);
        interaction.hovered = true;
        retarget(ui, node, *interaction);
        set(*node.interaction, interaction);
    }

    wanted := cursor_for(node);

    ui.input.cursor = wanted;

    if wanted != ui.applied_cursor {
        ui.applied_cursor = wanted;
        if ui.hooks.set_cursor ui.hooks.set_cursor(ui.native_window, wanted);
    }

    tooltip_hover(ui, node);
}

// Sends the shape under the pointer to the platform again, whether or not it changed. The system forgets the shape when
// the app is deactivated or the pointer leaves the window, so a remembered shape cannot be trusted after either.
refresh_cursor :: (ui: *UI_State) {
    wanted := cursor_for(ui.hover);

    ui.input.cursor = wanted;
    ui.applied_cursor = wanted;
    if ui.hooks.set_cursor ui.hooks.set_cursor(ui.native_window, wanted);
}

// The shape the pointer shows over `node`: the one the node asks for, else a hand for anything
// that reacts to a click, else the arrow.
cursor_for :: (node: *Node) -> Cursor_Kind {
    if !node return .ARROW;
    if node.cursor != .ARROW return node.cursor;
    if node.on_click.proc || node.on_double_click.proc return .HAND;

    return .ARROW;
}

set_pressed :: (ui: *UI_State, node: *Node) {
    if ui.pressed == node return;

    old := ui.pressed;

    ui.pressed = node;

    if old {
        interaction := peek(*old.interaction);
        interaction.pressed = false;
        retarget(ui, old, *interaction);
        set(*old.interaction, interaction);
    }

    if node {
        interaction := peek(*node.interaction);
        interaction.pressed = true;
        retarget(ui, node, *interaction);
        set(*node.interaction, interaction);
    }
}

cancel_timer :: (ui: *UI_State, timer: *Timer) {
    for ui.timers {
        if it == timer {
            array_ordered_remove_by_index(*ui.timers, it_index);
            break;
        }
    }
}

// Runs the timers that are due, earliest first. One that a handler arms waits for the next frame even
// when it is already due, so a timer that re-arms itself with no delay leaves the frame to finish.
run_timers :: (ui: *UI_State) {
    armed := ui.timers_armed;

    while true {
        due: *Timer;

        for ui.timers {
            if it.due <= ui.now && it.serial <= armed && (!due || it.due < due.due) due = it;
        }

        if !due break;

        handler := due.handler;

        cancel_timer(ui, due);
        forget_cleanup(due.owner, due);
        free(due);
        handler.proc(handler.data);
    }
}
