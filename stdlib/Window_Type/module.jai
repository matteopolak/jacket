// The type of a native window handle, so code can pass windows around without importing the
// system's window module: an X11 `Window` on Linux, an `HWND` on Windows, an `NSWindow` pointer
// on macOS, an `ANativeWindow` pointer on Android and a `UIWindow` pointer, untyped, on iOS.

#if OS == .LINUX {
    // The native window handle on this system; `INVALID_WINDOW` is the one that names no window.
    // Sources: [@saverio-cioccolini/no_api, module.jai:61], [@unnabbo/no_api, module.jai:61], [@kevinw/peel, src/SGPU_App_Common.jai:708]
    Window_Type :: X11.Window;
    // The value that names no window.
    // Sources: [@yasinkaraaslan/gaco, Gaco/backends/opengl.jai:144], [@irvingwash/pcompa, main.jai:232], [@qiekn/jai-software-rasterizer, 666_playground/modules/Checkno/backend/gl.jai:109]
    INVALID_WINDOW: Window_Type : 0;
} else #if OS == .WINDOWS {
    // The native window handle on this system; `INVALID_WINDOW` is the one that names no window.
    // Sources: [@saverio-cioccolini/no_api, module.jai:61], [@unnabbo/no_api, module.jai:61], [@kevinw/peel, src/SGPU_App_Common.jai:708]
    Window_Type :: Windows.HWND;
    // The value that names no window.
    // Sources: [@yasinkaraaslan/gaco, Gaco/backends/opengl.jai:144], [@irvingwash/pcompa, main.jai:232], [@qiekn/jai-software-rasterizer, 666_playground/modules/Checkno/backend/gl.jai:109]
    INVALID_WINDOW: Window_Type : null;
} else #if OS == .MACOS {
    // The native window handle on this system; `INVALID_WINDOW` is the one that names no window.
    // Sources: [@saverio-cioccolini/no_api, module.jai:61], [@unnabbo/no_api, module.jai:61], [@kevinw/peel, src/SGPU_App_Common.jai:708]
    Window_Type :: *ObjC.NSWindow;
    // The value that names no window.
    // Sources: [@yasinkaraaslan/gaco, Gaco/backends/opengl.jai:144], [@irvingwash/pcompa, main.jai:232], [@qiekn/jai-software-rasterizer, 666_playground/modules/Checkno/backend/gl.jai:109]
    INVALID_WINDOW: Window_Type : null;
} else #if OS == .ANDROID {
    // The native window handle on this system; `INVALID_WINDOW` is the one that names no window.
    // Sources: [@saverio-cioccolini/no_api, module.jai:61], [@unnabbo/no_api, module.jai:61], [@kevinw/peel, src/SGPU_App_Common.jai:708]
    Window_Type :: *Android.ANativeWindow;
    // The value that names no window.
    // Sources: [@yasinkaraaslan/gaco, Gaco/backends/opengl.jai:144], [@irvingwash/pcompa, main.jai:232], [@qiekn/jai-software-rasterizer, 666_playground/modules/Checkno/backend/gl.jai:109]
    INVALID_WINDOW: Window_Type : null;
} else #if OS == .IOS {
    // The native window handle on this system; `INVALID_WINDOW` is the one that names no window.
    // Sources: [@saverio-cioccolini/no_api, module.jai:61], [@unnabbo/no_api, module.jai:61], [@kevinw/peel, src/SGPU_App_Common.jai:708]
    Window_Type :: *void;
    // The value that names no window.
    // Sources: [@yasinkaraaslan/gaco, Gaco/backends/opengl.jai:144], [@irvingwash/pcompa, main.jai:232], [@qiekn/jai-software-rasterizer, 666_playground/modules/Checkno/backend/gl.jai:109]
    INVALID_WINDOW: Window_Type : null;
} else #if OS == .PS5 || OS == .NN_SWITCH2 {
    // The native window handle on this system; `INVALID_WINDOW` is the one that names no window.
    // Sources: [@saverio-cioccolini/no_api, module.jai:61], [@unnabbo/no_api, module.jai:61], [@kevinw/peel, src/SGPU_App_Common.jai:708]
    Window_Type :: *void;
    // The value that names no window.
    // Sources: [@yasinkaraaslan/gaco, Gaco/backends/opengl.jai:144], [@irvingwash/pcompa, main.jai:232], [@qiekn/jai-software-rasterizer, 666_playground/modules/Checkno/backend/gl.jai:109]
    INVALID_WINDOW: Window_Type : null;
} else #if OS == .WASM {
    // In the browser a program draws to the page's one canvas, which has no handle: every window
    // value names it.
    // Sources: [@saverio-cioccolini/no_api, module.jai:61], [@unnabbo/no_api, module.jai:61], [@kevinw/peel, src/SGPU_App_Common.jai:708]
    Window_Type :: *void;
    // The value that names no window.
    // Sources: [@yasinkaraaslan/gaco, Gaco/backends/opengl.jai:144], [@irvingwash/pcompa, main.jai:232], [@qiekn/jai-software-rasterizer, 666_playground/modules/Checkno/backend/gl.jai:109]
    INVALID_WINDOW: Window_Type : null;
} else {
    #assert false, "Window_Type has no native handle for this target";
}

#scope_module
#if OS == .LINUX {
    X11 :: #import "X11";
}

#if OS == .WINDOWS {
    Windows :: #import "internal/bindings/windows-api/types";
}

#if OS == .MACOS {
    ObjC :: #import "Objective_C/AppKit";
}

#if OS == .ANDROID {
    Android :: #import "Android";
}
