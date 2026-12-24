// test: only(.LINUX)
// Reviewed module-owned clipboard buffers, public storage and initialized
// Display locking. Native execution requires an actual X server.
#import "Basic";
X :: #import "X11";
Link :: #import "internal/window/x11-link";

main :: () {
    display := X.XOpenDisplay(null);

    assert(display != null);
    X.x_global_display = display;
    Link.session.clipboard.text = alloc_string(17);
    Link.session.clipboard.pixels = cast(*u8) alloc(24);
    Link.session.clipboard.width = 3;
    Link.session.clipboard.height = 2;
    Link.session.clipboard.pitch = 12;
    X.x_release_clipboard_data();
    assert(Link.session.clipboard.text.data == null);
    assert(Link.session.clipboard.text.count == 0);
    assert(Link.session.clipboard.pixels == null);
    assert(Link.session.clipboard.width == 0 && Link.session.clipboard.height == 0 && Link.session.clipboard.pitch == 0);
    X.x_release_clipboard_data();
    X.x_global_display = null;
    X.XCloseDisplay(display);
}

// Ours: checks our X11 module's helpers

//= exit 0
