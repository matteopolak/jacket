// Ours: the shared display connection has an input context when the server's input method gives one.
// test: only(.LINUX)
#import "Basic";
#import "X11";
Link :: #import "internal/window/x11-link";

main :: () {
    probe := XOpenDisplay(null);

    // Without a display there is nothing to open a context on.
    if probe {
        init_global_display();
        assert(!Link.session.input_method || Link.session.input_context != null, "no input context");

        // Closed only now: a server whose last client leaves resets, and refuses connections while it does.
        XCloseDisplay(probe);
    }

    print("ok\n");
}

//= stdout
//| ok
