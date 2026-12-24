// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") serial
// `Window_Info.specific` holds what the window's platform draws with: the GLX window on Linux, the device context
// on Windows. Both are set once the window has been drawn into, and a window drawn into later has its own.
#import "Basic";
#import "Window_Creation";
#import "Input";
#import "Simp";

main :: () {
    first := create_window(200, 150, "specific first");
    second := create_window(100, 100, "specific second");

    set_render_target(first);
    set_render_target(second);
    update_window_events();

    a := find_window_info(first);
    b := find_window_info(second);

    assert(a != null && b != null, "both windows are known");

    #if OS == .LINUX {
        assert(a.specific.glx_window != 0, "the first window has a GLX window");
        assert(b.specific.glx_window != 0, "the second window has a GLX window");
        assert(a.specific.glx_window != b.specific.glx_window, "each window has its own GLX window");
        assert(a.specific.glx_window == cast(u64) first, "Simp draws into the window itself");
    } else #if OS == .WINDOWS {
        assert(a.specific.hdc != null, "the first window has a device context");
        assert(b.specific.hdc != null, "the second window has a device context");
        assert(a.specific.hdc != b.specific.hdc, "each window has its own device context");
    } else {
        assert(size_of(type_of(a.specific)) == 0, "nothing platform-specific is kept");
    }

    print("ok\n");
}

// Cites: [@jblow-stream-2022-02-11-dangerous-nights-crew-florida-edition, 1:58:45], [@focus-editor/focus, modules/Simp/backend/gl.jai:162], [@jblow-stream-2025-07-14-compiler-game-programming, 3:17:09]
//= stdout
//| ok
//= exit 0
