// The browser has one canvas and no window handles, so only the pointer query is answered: the host
// (crates/jai-wasm/js/webgpu_host.mjs) keeps the last pointer position the page sent and the canvas size.

// Where the mouse is over the canvas, in canvas pixels: `x, y, success`. `win` is any window value, as
// every one of them names the canvas. `success` is false before the pointer has been over the canvas,
// and when the program runs without a page.
//
// - right_handed: counts `y` up from the bottom of the canvas instead of down from the top.
//
// ```jai,no_run
// x, y, ok := get_mouse_pointer_position(WT.INVALID_WINDOW, false);
// ```
// Sources: [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:55:03], [@qiekn/enigmash, src/editor/editor.jai:840], [@mohankumargupta/shortcuts, shortcuts.jai:107]
get_mouse_pointer_position :: (win: Window_Type, right_handed: bool) -> x: int, y: int, success: bool {
    return get_mouse_pointer_position(right_handed);
}

// Where the mouse is over the canvas, in canvas pixels: `x, y, success`.
//
// ```jai,no_run
// x, y, ok := get_mouse_pointer_position();
// ```
// Sources: [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:55:03], [@qiekn/enigmash, src/editor/editor.jai:840], [@mohankumargupta/shortcuts, shortcuts.jai:107]
get_mouse_pointer_position :: (right_handed := false) -> x: int, y: int, success: bool {
    name := "jai_canvas_pointer";
    if !jai_host_provides(name.data, cast(u64) name.count) return 0, 0, false;

    x, y: s32;
    if jai_canvas_pointer(*x, *y) == 0 return 0, 0, false;

    if right_handed {
        width, height: u32;
        jai_canvas_size(*width, *height);
        y = cast(s32) height - 1 - y;
    }

    return x, y, true;
}

#scope_file

Wasm_Host :: #import "internal/bindings/wasm-host";

jai_host_provides :: Wasm_Host.jai_host_provides;
jai_canvas_pointer :: Wasm_Host.jai_canvas_pointer;
jai_canvas_size :: Wasm_Host.jai_canvas_size;
