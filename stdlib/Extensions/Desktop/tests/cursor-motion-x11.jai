// test: only(.LINUX) serial
// Ours: the cursor set_mouse_cursor chose stays as the pointer moves over the window
#import "Basic";
#load "../module.jai";
WC :: #import "Window_Creation";
X :: #import "X11";

main :: () {
    window := WC.create_window(200, 100, "cursor motion");

    for 1..10 {
        update_events();
        sleep_milliseconds(10);
    }

    X.XWarpPointer(X.x_global_display, 0, window, 0, 0, 0, 0, 20, 20);

    for cursor: Mouse_Cursor.[.TEXT, .HAND, .ARROW] {
        set_mouse_cursor(window, cursor);
        chosen := shown_serial();

        for 1..5 {
            X.XWarpPointer(X.x_global_display, 0, window, 0, 0, 0, 0, cast(s32) (30 + it), 30);
            X.XSync(X.x_global_display, 0);
            update_events();
            sleep_milliseconds(10);
        }

        assert(shown_serial() == chosen, "% was replaced as the pointer moved", cursor);
    }

    print("ok\n");
}

// Each cursor the server shows has its own serial number.
xfixes :: #system_library "Xfixes";

XFixesCursorImage :: struct {
    x, y: s16;
    width, height, xhot, yhot: u16;
    cursor_serial: u64;
    pixels: *u64;
    atom: u64;
    name: *u8;
}

XFixesGetCursorImage :: (display: *X.Display) -> *XFixesCursorImage #foreign xfixes;

shown_serial :: () -> u64 {
    X.XSync(X.x_global_display, 0);
    image := XFixesGetCursorImage(X.x_global_display);

    assert(image != null, "XFixesGetCursorImage");
    serial := image.cursor_serial;

    X.XFree(image);

    return serial;
}

//= stdout
//| ok
//= exit 0
