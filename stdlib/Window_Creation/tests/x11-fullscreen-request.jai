// test: only(.LINUX)
// Ours: `toggle_fullscreen` asks the window manager as EWMH says: a `_NET_WM_STATE` message to the root window with
// 1 (add) or 0 (remove), then the atom of the state. The test listens on the root window as a window manager does.
#import "Basic";
W :: #import "Window_Creation";
X :: #import "X11";

main :: () {
    window := W.create_window(200, 100, "fullscreen request");

    assert(window != W.WT.INVALID_WINDOW);
    display := X.x_global_display;
    state := X.XInternAtom(display, "_NET_WM_STATE", 0);
    fullscreen := X.XInternAtom(display, "_NET_WM_STATE_FULLSCREEN", 0);

    X.XSelectInput(display, X.XDefaultRootWindow(display), X.SubstructureNotifyMask);

    for desired: bool.[true, false] {
        saved: W.Saved_Window_Info;

        assert(W.toggle_fullscreen(window, desired, *saved), "the request was not sent");
        X.XSync(display, 0);
        event: X.XEvent;

        while true {
            assert(X.XCheckTypedEvent(display, X.ClientMessage, *event) != 0, "no request for fullscreen %", desired);
            if event.xclient.message_type == state break;
        }

        assert(event.xclient.window == window && event.xclient.format == 32);
        assert(event.xclient.data.l[0] == xx desired, "fullscreen % asks for action %", desired, event.xclient.data.l[0]);
        assert(cast(X.Atom) event.xclient.data.l[1] == fullscreen, "the state is atom %, not %", event.xclient.data.l[1], fullscreen);
    }
}

//= exit 0
