// A pane that shows a texture the app rendered on the UI's GPU, such as a game viewport in an
// editor. The pane tells the app its size in pixels so the app can resize its render target, and
// passes it pointer and keyboard input in pane-local pixels for camera controls and picking.

// What happened to a `gpu_view` pane.
//
// ```jai
// event := Gpu_View_Event.{ kind = .DOWN, x = 10, y = 20, button = .RIGHT };
// assert(event.kind == .DOWN && event.button == .RIGHT);
// ```
Gpu_View_Event_Kind :: enum u8 {
    MOVE; // the pointer moved over the pane, or, while a button is held, anywhere
    DOWN; // a mouse button went down on the pane
    UP; // a button that went down on the pane came up, wherever the pointer is
    WHEEL; // the wheel turned over the pane
    KEY; // a key went down while the pane has focus
    KEY_UP; // a key was let go while the pane has focus; on FOCUS_LOST treat every key as let go
    TEXT; // a character was typed while the pane has focus
    FOCUS_LOST; // another widget, or another window, took the keyboard focus
}

// One input event for a `gpu_view` pane. Positions are in physical pixels from the pane's top
// left corner, the same units as the size `on_resize` reports, and may be outside the pane while
// a button is held (drag capture).
//
// ```jai
// event := Gpu_View_Event.{ kind = .MOVE, x = 4, y = 8, dx = 1, dy = 0 };
// assert(event.x == 4 && event.dx == 1);
// ```
Gpu_View_Event :: struct {
    kind: Gpu_View_Event_Kind;
    x: float; // pointer position in the pane
    y: float;
    dx: float; // MOVE: how far the pointer moved since the last event; WHEEL: the amount scrolled
    dy: float;
    button: Mouse_Button; // DOWN and UP
    key: Key_Code; // KEY and KEY_UP
    repeat: bool; // KEY: an auto-repeat
    character: u32; // TEXT: one code point
    mods: Modifiers;
}

// A procedure called when a pane's size in pixels changes. Make one with `gpu_resize_handler`.
Gpu_Resize_Handler :: struct {
    proc: (data: *void, width: int, height: int);
    data: *void;
}

// A procedure called with a pane's input. Make one with `gpu_input_handler`.
Gpu_Input_Handler :: struct {
    proc: (data: *void, event: Gpu_View_Event);
    data: *void;
}

// A `Gpu_Resize_Handler` that calls `proc(data, width, height)`.
//
// - data: passed to `proc`. It must outlive the pane.
// - proc: what to run, with the pane's new size in pixels.
//
// ```jai
// #import "Extensions/Linear";
// size := Vec2.{};
// handler := gpu_resize_handler(*size, (size: *Vec2, width: int, height: int) {
//     size.* = .{ cast(float) width, cast(float) height };
// });
// handler.proc(handler.data, 640, 360);
// assert(size.x == 640 && size.y == 360);
// ```
gpu_resize_handler :: (data: *$D, proc: (*D, int, int)) -> Gpu_Resize_Handler {
    return .{ cast((data: *void, width: int, height: int)) proc, data };
}

// A `Gpu_Input_Handler` that calls `proc(data, event)`.
//
// - data: passed to `proc`. It must outlive the pane.
// - proc: what to run for each event.
//
// ```jai
// moves := 0;
// handler := gpu_input_handler(*moves, (moves: *int, event: Gpu_View_Event) {
//     if event.kind == .MOVE moves.* += 1;
// });
// handler.proc(handler.data, .{ kind = .MOVE });
// assert(moves == 1);
// ```
gpu_input_handler :: (data: *$D, proc: (*D, Gpu_View_Event)) -> Gpu_Input_Handler {
    return .{ cast((data: *void, event: Gpu_View_Event)) proc, data };
}

// Options for `gpu_view`.
//
// ```jai
// options := Gpu_View_Options.{ style = .{ grow = 1, min_height = 120 } };
// assert(options.style.grow == 1);
// ```
Gpu_View_Options :: struct {
    style: Node_Style = .{ grow = 1, min_width = 16, min_height = 16 }; // how big the pane is; it fills its container by default
    on_resize: Gpu_Resize_Handler; // called after layout when the size in pixels changed, and once at the start
    on_input: Gpu_Input_Handler; // pointer, wheel and key events; see `Gpu_View_Event`
}

// Show a texture view the app renders into, stretched over the pane and drawn opaque. Make the
// texture on the UI's device (`Gpu.device`) with the `TextureBinding` usage; it should match the
// size `on_resize` reports. When the app makes a new texture, set the signal to its view; when it
// draws into the same texture again, call `refresh_gpu_view`. The app keeps the view alive until
// the signal no longer holds it and the next frame has been drawn.
//
// - view: the signal holding the texture view to show. A null view shows a plain panel.
// - options: the pane's style, and the handlers for its size and for input.
//
// ```jai,no_run
// #import "Basic";
// #import "Extensions/UI";
// #import "Extensions/WebGPU";
//
// Viewport :: struct {
//     view: *Signal(WGPUTextureView);
//     width: int;
//     height: int;
// }
//
// build :: (app: *Viewport) {
//     app.view = signal(cast(WGPUTextureView) null);
//     gpu_view(app.view, .{
//         on_resize = gpu_resize_handler(app, (app: *Viewport, width: int, height: int) {
//             app.width = width; // make a new render target of this size
//             app.height = height;
//         }),
//         on_input = gpu_input_handler(app, (app: *Viewport, event: Gpu_View_Event) {
//             if event.kind == .DOWN print("pick at % %\n", event.x, event.y);
//         }),
//     });
// }
// ```
gpu_view :: (view: *Signal(WGPUTextureView), options: Gpu_View_Options = .{}) -> *Node {
    ui := context.ui;
    node := widget(.LEAF, .CUSTOM, options.style);
    node.pointer = true;
    node.focusable = true;
    node.wants_hover = true;
    node.all_buttons = true;
    node.wants_key_up = true;
    node.cursor = .ARROW;
    node.paint = gpu_view_paint;

    data := scoped_new(Gpu_View_Data);
    data.view = view;
    data.node = node;
    data.on_resize = options.on_resize;
    data.on_input = options.on_input;
    data.reported = .{ -1, -1 };
    node.paint_data = data;
    node.on_input = .{ gpu_view_input, data };
    node.takes_wheel = true;

    array_add(*ui.gpu_views, node);

    erased: *void = data;

    on_cleanup(erased, (erased: *void) {
        data := cast(*Gpu_View_Data) erased;
        remove_value(*data.node.ui.gpu_views, data.node);
    });

    return node;
}

// Draw the pane again with the same texture view: the app rendered into the texture and the new
// picture should reach the window. Nothing else about the UI is redone.
//
// - node: the pane `gpu_view` returned.
//
// ```jai
// #import "Extensions/WebGPU";
// ui := headless(.{ width = 100, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     gpu_view(signal(cast(WGPUTextureView) 16));
// });
// frame(*ui);
// assert(!frame(*ui));
// pane := find_role(*ui, .CUSTOM);
// refresh_gpu_view(pane);
// assert(frame(*ui)); // there is a new picture to present
// ```
refresh_gpu_view :: (node: *Node) {
    invalidate_paint(node);
}

// The size in pixels the pane last told its `on_resize` handler: its rectangle times the window's scale.
//
// - node: the pane `gpu_view` returned.
//
// ```jai
// #import "Extensions/WebGPU";
// ui := headless(.{ width = 200, height = 100, scale = 2 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for row() {
//         gpu_view(signal(cast(WGPUTextureView) null), .{ style = .{ width = 50, height = 20 } });
//     }
// });
// frame(*ui);
// pane := find_role(*ui, .CUSTOM);
// width, height := gpu_view_size(pane);
// assert(width == 100 && height == 40);
// ```
gpu_view_size :: (node: *Node) -> width: int, height: int {
    data := cast(*Gpu_View_Data) node.paint_data;
    return cast(int) data.reported.x, cast(int) data.reported.y;
}

#scope_module

Gpu_View_Data :: struct {
    view: *Signal(WGPUTextureView);
    node: *Node;
    on_resize: Gpu_Resize_Handler;
    on_input: Gpu_Input_Handler;
    reported: Vec2; // the size in pixels the app was last told
    last_x: float;
    last_y: float;
}

gpu_view_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Gpu_View_Data) node.paint_data;
    view := get(data.view);

    if view draw_gpu_view(ui, node.rect, view);
    else draw_rect(ui, node.rect, theme().surface);
}

// Tell every pane whose size in pixels changed, once layout is final.
report_gpu_view_sizes :: (ui: *UI_State) {
    scale := ui.text.scale;

    for ui.gpu_views {
        data := cast(*Gpu_View_Data) it.paint_data;
        size := Vec2.{ round_half_up(it.rect.w * scale), round_half_up(it.rect.h * scale) };

        if size == data.reported continue;

        data.reported = size;

        if data.on_resize.proc data.on_resize.proc(data.on_resize.data, cast(int) size.x, cast(int) size.y);
    }
}

gpu_view_input :: (erased: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    data := cast(*Gpu_View_Data) erased;
    handler := data.on_input;

    scale := ui.text.scale;
    out: Gpu_View_Event;
    out.x = (ui.input.mouse_x - node.rect.x) * scale;
    out.y = (ui.input.mouse_y - node.rect.y) * scale;
    out.mods = ui.input.mods;

    if event.kind == {
        case .MOUSE_MOVE;
            out.kind = .MOVE;
            out.dx = out.x - data.last_x;
            out.dy = out.y - data.last_y;
        case .MOUSE_DOWN;
            out.kind = .DOWN;
            out.button = event.button;
        case .MOUSE_UP;
            out.kind = .UP;
            out.button = event.button;
        case .SCROLL;
            out.kind = .WHEEL;
            out.dx = event.dx;
            out.dy = event.dy;
        case .KEY;
            out.kind = .KEY;
            out.key = event.key;
            out.repeat = event.repeat;
            out.mods = event.mods;
        case .KEY_UP;
            out.kind = .KEY_UP;
            out.key = event.key;
            out.mods = event.mods;
        case .TEXT;
            out.kind = .TEXT;
            out.character = event.character;
            out.mods = event.mods;
        case .FOCUS_LOST;
            out.kind = .FOCUS_LOST;
        case;
            return;
    }

    data.last_x = out.x;
    data.last_y = out.y;

    if handler.proc handler.proc(handler.data, out);
}
