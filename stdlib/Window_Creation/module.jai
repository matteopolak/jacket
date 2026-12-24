// Opens native windows (Cocoa, Win32 or X11) with an OpenGL surface. In a browser only
// `get_mouse_pointer_position` exists, and it reads the page's canvas.
//
// `create_window` makes one; `get_dimensions`, `get_mouse_pointer_position` and `toggle_fullscreen`
// query and change it. Read input with the `Input` module.
//
// ```jai,no_run
// #import "Window_Creation";
// #import "Input";
//
// window := create_window(800, 600, "hello");
// assert(window != WT.INVALID_WINDOW);
// while true {
//     update_window_events();
//     for events_this_frame if it.type == .QUIT return;
// }
// ```

// test: skip_on(.WASM, .ANDROID, .IOS, reason = "Window_Creation makes no windows on wasm, Android or iOS")

#module_parameters(
    // The sample count of new windows.
    // Sources: [@roeyb1/sgpu, examples/utils/macos_window.jai:69], [@qiekn/mewlife, modules/imgui_sgpu/input.jai:222], [@weirdbirds/jay_render, module.jai:40]
    DEFAULT_MSAA: s32 = 4
);

WT :: #import "Window_Type";

// The native window handle. Its type depends on the target: an `X11.Window` (an integer) on Linux,
// an `HWND` on Windows, and a pointer on macOS (`*NSWindow`), Android and iOS. So "no window" is `0`
// in one place and `null` in another, and `window == null` does not compile on Linux.
//
// To stay portable, never write the literal. A variable of the type starts as "no window" on every
// target, and `WT.INVALID_WINDOW` is the same value as a constant to compare against or assign.
// Handles compare with `==` on all targets.
//
// ```jai
// no_window: Window_Type;
// assert(no_window == WT.INVALID_WINDOW);
//
// window := no_window;
// if window == WT.INVALID_WINDOW window = no_window;
// ```
// Sources: [@irvingwash/pcompa, main.jai:22], [@arjenwitteveen/jai-midi, examples/keys.jai:26], [@qiekn/enigmash, src/core/graphics.jai:28]
Window_Type :: WT.Window_Type;

#if OS == .LINUX {
    // The position and size to restore after leaving full screen; `toggle_fullscreen` fills it in.
    // Sources: [@qiekn/enigmash, src/main.jai:11], [@jdiaz97/bombjai, src/core/types.jai:235], [@thepauljones/number-bowl, main.jai:82]
    Saved_Window_Info :: struct {}

    #load "x11-queries.jai";
    #load "x11-create.jai";
} else #if OS == .WINDOWS {
    // The Win32 window style of a window other than the main one.
    // Sources: [@paylanon/bbfov, common.jai:104]
    SECONDARY_WINDOW_STYLE: u32 : Windows.WS_OVERLAPPED | Windows.WS_CAPTION | Windows.WS_SYSMENU | Windows.WS_THICKFRAME;

    // The position and size to restore after leaving full screen; `toggle_fullscreen` fills it in.
    // Sources: [@qiekn/enigmash, src/main.jai:11], [@jdiaz97/bombjai, src/core/types.jai:235], [@thepauljones/number-bowl, main.jai:82]
    Saved_Window_Info :: struct {
        rect: Windows.RECT;
        style: s32;
        ex_style: s32;
    }

    #load "win32-queries.jai";
    #load "win32-create.jai";
} else #if OS == .MACOS {
    // Whether the application has been set up.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:47:30]
    application_initialized := false;

    // The position and size to restore after leaving full screen; `toggle_fullscreen` fills it in.
    // Sources: [@qiekn/enigmash, src/main.jai:11], [@jdiaz97/bombjai, src/core/types.jai:235], [@thepauljones/number-bowl, main.jai:82]
    Saved_Window_Info :: struct {
        mask: NSWindowStyleMask;
        window_frame: Foundation.NSRect;
    }

    #load "cocoa-queries.jai";
} else #if OS == .WASM {
    // The position and size to restore after leaving full screen; `toggle_fullscreen` fills it in.
    // Sources: [@qiekn/enigmash, src/main.jai:11], [@jdiaz97/bombjai, src/core/types.jai:235], [@thepauljones/number-bowl, main.jai:82]
    Saved_Window_Info :: struct {}

    #load "wasm-queries.jai";
} else #if OS == .ANDROID || OS == .IOS {
    // The position and size to restore after leaving full screen; `toggle_fullscreen` fills it in.
    // Sources: [@qiekn/enigmash, src/main.jai:11], [@jdiaz97/bombjai, src/core/types.jai:235], [@thepauljones/number-bowl, main.jai:82]
    Saved_Window_Info :: struct {}
} else {
    #assert false, "Window_Creation has no declarations for this target";
}

#scope_module

DEFAULT_WINDOW_CREATION_COLOR :: float.[0.15, 0.15, 0.2];

#if OS == .LINUX {
    #import "X11";
    Connection :: #import "internal/window/connection";
}

#if OS == .WINDOWS {
    Windows :: #import "internal/bindings/windows-api/user";
    Styles :: #import "internal/window/win32-styles";
}

#if OS == .MACOS {
    ObjC :: #import "Objective_C/AppKit";
    Foundation :: #import "Objective_C";
    #import "Objective_C/AppKit";
    #import "macOS";
}
