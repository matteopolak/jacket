// test: only(.LINUX) serial
// Ours: on X11 wait_for_events sleeps on the display connection. It reports a timeout when nothing came, and an event sent
// to the window ends the wait at once, with or without the pointer being watched.
// Serial: a wait ends by its time only when no other test's window covers this one and sends it an Expose.
#load "../module.jai";
WC :: #import "Window_Creation";
X :: #import "X11";

main :: () {
    window := WC.create_window(200, 100, "wait");

    assert(window != WT.INVALID_WINDOW);
    X.XSync(X.x_global_display, 0);

    // The server sends the events of mapping the window (map, configure, expose) as it processes them; take them all.
    settled := false;

    for 1..50 {
        update_events();

        if !wait_for_events(0.05) {
            settled = true;
            break;
        }
    }

    assert(settled, "the events of creating the window end");
    assert(!wait_for_events(0.02), "nothing is waiting, so the wait ends by its time");

    assert(watch_pointer(window), "X11 can announce the pointer");
    assert(!watch_pointer(WT.INVALID_WINDOW));

    event: X.XEvent;

    event.xcrossing.type = X.EnterNotify;
    event.xcrossing.display = X.x_global_display;
    event.xcrossing.window = window;
    event.xcrossing.root = X.XDefaultRootWindow(X.x_global_display);
    event.xcrossing.same_screen = 1;
    X.XSendEvent(X.x_global_display, window, 0, X.EnterWindowMask, *event);
    X.XSync(X.x_global_display, 0);

    // A long wait is only fast if the event wakes it.
    assert(wait_for_events(1000), "the pointer entering the window wakes the wait");
    update_events();
}

//= exit 0
