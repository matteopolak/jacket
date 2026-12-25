// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
// A drag-resize with `.SNAP_EW` or `.SNAP_NS` chosen lands on `info.snap_to_size` when it ends within the snap margin, unless
// Shift is held.
#import "Basic";
Input :: #import "Input";
G :: #import "GetRect";

key :: (code: Input.Key_Code, down: bool) {
    G.getrect_handle_event(.{ type = .KEYBOARD, key_code = code, key_pressed = ifx down then cast(u32) 1 else cast(u32) 0 });
}

// Drags the east edge by 5 pixels from a width of `width` and returns the width after.
drag_east :: (flags: G.Resize_Controls, width: float, snap: float) -> float {
    info: G.Subwindow_Info;
    state: G.Subwindow_State;
    full := G.Rect.{ 0, 0, width, 95 };

    info.snap_to_size = .{ snap, 100 };
    state.info = *info;
    state.dragging = .RESIZE;
    state.dragging_resize_control = flags;
    G.mouse_position = .{ 0, 0 };
    state.dragging_last = .{ 0, 0 };
    G.mouse_position = .{ 5, 0 };
    G.update_dragging(*state, *full);

    return full.w;
}

main :: () {
    G.render_width = 1000;
    G.render_height = 1000;
    key(.MOUSE_BUTTON_LEFT, true);

    // The margin is 2% of the render height: 20 pixels.
    assert(drag_east(.EAST | .SNAP_EW, 190, 200) == 200);
    assert(drag_east(.EAST | .SNAP_EW, 150, 200) == 155);
    assert(drag_east(.EAST, 190, 200) == 195);

    key(.SHIFT, true);
    assert(drag_east(.EAST | .SNAP_EW, 190, 200) == 195);
    key(.SHIFT, false);

    print("ok\n");
}

// Cites: [@jblow-stream-2022-03-13-ui-situation, 0:25:46], [@bit69tream/nbtex, gui.jai:249], [@danieltan1517/chess-jai, ui.jai:1158]
//= stdout
//| ok
