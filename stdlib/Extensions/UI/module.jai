// A native user interface library for jaic programs.
// @experimental
//
// Windows, rendering and text are our own: the window comes from `Window_Creation`, drawing from
// `Extensions/WebGPU` (Metal, Vulkan or D3D12 natively, the page's WebGPU in the playground) and
// text from FreeType into a glyph atlas. Widgets are built once. What changes over time lives in
// signals (`signal`, `memo`), and each text, style or paint that reads one is
// redone alone when it changes. A frame with nothing changed does nothing. Containers are `for`
// blocks.
//
// ```jai,no_run
// #import "Basic";
// #import "Extensions/UI";
//
// Counter :: struct {
//     count: *Signal(int);
// }
//
// main :: () {
//     app: Counter;
//     run_app(.{ title = "Counter", width = 320, height = 200 }, *app, build);
// }
//
// build :: (app: *Counter) {
//     app.count = signal(0);
//     for column(.{ gap = 8, padding = 16 }) {
//         label(app, (app: *Counter) -> string {
//             return tprint("Clicked % times", get(app.count));
//         });
//         button("Click me", .{ on_click = handler(app, (app: *Counter) {
//             set(app.count, peek(app.count) + 1);
//         }) });
//     }
// }
// ```
//
// Tests build the same procedures without a window or a GPU (`headless`, `mount`, `frame`,
// `click`, `layout_dump`) and count the work a change causes in `ui.stats`.

// test: skip_on(.WASM, reason = "Extensions/UI has no WebAssembly backend")

#module_parameters(
    // Warns about layout mistakes, such as focusable elements with no size.
    DEBUG_WARNINGS := true
);

#import "Basic";
#import "Math";
#import "Hash_Table";
#import "Flat_Pool";
#import "File";
#import "Input";
#import "freetype";
#import "Extensions/Environment";
#import "Extensions/Text_Buffer";
Utf8 :: #import "Extensions/Utf8";
#import "Extensions/WebGPU";
#import "Window_Type";
#import "Window_Creation";
#import "Extensions/Desktop";
#import "Clipboard";
#import "Extensions/Image";

#assert OS != .WASM "Extensions/UI needs a native window and GPU, and has no WebAssembly backend yet";

#load "pool.jai";
#load "reactive.jai";
#load "types.jai";
#load "theme.jai";
#load "text.jai";
#load "input.jai";
#load "tree.jai";
#load "layout.jai";
#load "draw.jai";
#load "dynamic.jai";
#load "virtual.jai";
#load "widgets.jai";
#load "text_edit.jai";
#load "headless.jai";
#load "render.jai";
#load "app.jai";
