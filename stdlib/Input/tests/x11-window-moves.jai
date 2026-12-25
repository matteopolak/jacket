// test: only(.LINUX) serial
// Ours: a move is reported in screen coordinates, also for a window that a window manager has put in a frame
#import "Basic";
#import "Window_Creation";
#import "Input";
#load "support/x11-fixtures.jai";

main :: () {
    window := create_window(200, 100, "jaic window moves");
    display := x_global_display;

    // A frame of the test's own stands in for the window manager's.
    frame := XCreateSimpleWindow(display, XDefaultRootWindow(display), 100, 80, 300, 200, 0, 0, 0);

    XMapWindow(display, frame);
    XReparentWindow(display, window, frame, 0, 0);
    XMapWindow(display, window);
    XMoveWindow(display, window, 5, 7);
    XSync(display, False);

    x, y: s32;

    for 1..400 {
        update_window_events();

        for get_window_moves() if it.window == window x, y = it.x, it.y;
        if x == 105 && y == 87 break;

        sleep_milliseconds(5);
    }

    assert(x == 105 && y == 87, "the window was reported at %, %", x, y);
    print("ok\n");
}

#import "X11";

//= stdout
//| ok
//= exit 0
