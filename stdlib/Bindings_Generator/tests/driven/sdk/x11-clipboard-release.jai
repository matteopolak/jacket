// Reviewed module-owned clipboard buffers, public storage and initialized
// Display locking. Native execution requires an actual X server.
#import "Basic";
X :: #import "X11";

main :: () {
    display := X.XOpenDisplay(null);

    assert(display != null);
    X.x_connection.display = display;
    X.x_connection.clipboard.text = alloc_string(17);
    X.x_connection.clipboard.pixels = cast(*u8) alloc(24);
    X.x_connection.clipboard.width = 3;
    X.x_connection.clipboard.height = 2;
    X.x_connection.clipboard.pitch = 12;
    X.x_release_clipboard_data();
    assert(X.x_connection.clipboard.text.data == null);
    assert(X.x_connection.clipboard.text.count == 0);
    assert(X.x_connection.clipboard.pixels == null);
    assert(X.x_connection.clipboard.width == 0 && X.x_connection.clipboard.height == 0 && X.x_connection.clipboard.pitch == 0);
    X.x_release_clipboard_data();
    X.x_connection.display = null;
    X.XCloseDisplay(display);
}
