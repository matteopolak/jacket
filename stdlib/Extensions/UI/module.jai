// A native user interface library for jaic programs.
// @experimental
//
// On Android the app's window comes from `Extensions/Android_App`; `run_app`, native menus and the clipboard are desktop
// only, and a window the UI would open itself cannot be made.
//
// Windows, rendering and text are our own: the window comes from `Window_Creation`, drawing from
// `Extensions/WebGPU` (Metal, Vulkan or D3D12 natively, the page's WebGPU in the playground) and
// text from FreeType into a glyph atlas. Widgets are built once. What changes over time lives in
// signals (`signal`, `memo`), and each text, style or paint that reads one is
// redone alone when it changes. A frame with nothing changed does nothing. Containers are `for`
// blocks.
//
// ```jai,no_run,skip_on(android, ios)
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
#import "Extensions/Linear";
#import "Hash_Table";
#import "Flat_Pool";
#import "File";
#import "Input";
#import "Extensions/Font";
#import "Extensions/Text_Buffer";
Utf8 :: #import "Extensions/Text";
#import "Extensions/WebGPU";
#import "Window_Type";
WT :: #import "Window_Type";
#import "Window_Creation";

#if OS == .MACOS {
    Close_Request :: #import "internal/window/close-request";
}

// Native menus, dialogs and the clipboard come from the desktop systems only.
#if OS == .MACOS || OS == .WINDOWS || OS == .LINUX {
    #import "Extensions/Desktop";
    #import "Clipboard";
} else {
    #import "internal/window/title-bar";
}

#import "Extensions/Image";
#import "Extensions/Color";
Json :: #import "Extensions/Json";
Term :: #import "Extensions/Terminal";

#assert OS != .WASM "Extensions/UI needs a native window and GPU, and has no WebAssembly backend yet";

#load "pool.jai";
#load "reactive.jai";
#load "types.jai";
#load "theme.jai";
#load "themes.jai";
#load "input.jai";
#load "tree.jai";
#load "animate.jai";
#load "overlay.jai";
#load "tooltip.jai";
#load "title_bar.jai";
#load "menu.jai";
#load "palette.jai";
#load "suggest.jai";
#load "drag.jai";
#load "layout.jai";
#load "scrollbar.jai";
#load "draw.jai";
#load "icons.jai";
#load "icon_jai_data.jai";
#load "shapes.jai";
#load "dynamic.jai";
#load "scroll.jai";
#load "virtual.jai";
#load "widgets.jai";
#load "empty_state.jai";
#load "tree_view.jai";
#load "tab_strip.jai";
#load "slider.jai";
#load "gpu_view.jai";
#load "dock.jai";
#load "split_tree.jai";
#load "text_edit.jai";
#load "terminal_view.jai";
#load "color_picker.jai";
#load "headless.jai";
#load "gpu.jai";
#load "report.jai";
#load "windows.jai";
#load "render.jai";
#load "idle.jai";
#load "translate.jai";

// The application loop opens a native window and sleeps on its events, which only the desktop systems offer; an Android
// app starts from `Extensions/Android_App`.
#if OS == .MACOS || OS == .WINDOWS || OS == .LINUX {
    #load "app.jai";
} else {
    #load "native-none.jai";
}
