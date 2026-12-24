// test: only(.LINUX) args("$TEMP/x11-initialization")
// Reviewed x11.md helper contracts; requires a real Linux X server to execute.
X :: #import "X11";
Link :: #import "internal/window/x11-link";

libc :: #library,system "c";

#import "internal/libc";

abort :: c_abort;

check :: (value: bool) {
    if !value abort();
}

main :: () {
    X.init_global_display();
    display := X.x_global_display;

    check(display != null);
    X.init_global_display();
    check(X.x_global_display == display);
    check(Link.session.atoms.unrelated == X.XInternAtom(display, "JXSelectionWindowProperty", 1));
    check(Link.session.atoms.png == 0 && Link.session.atoms.jpeg == 0);
    check(Link.session.dnd.aware == X.XInternAtom(display, "XdndAware", 1));
    check(Link.session.dnd.type_list == X.XInternAtom(display, "XdndTypeList", 1));
    check(Link.session.dnd.copy == X.XInternAtom(display, "XdndActionCopy", 1));
    parent := X.XCreateSimpleWindow(display, X.XDefaultRootWindow(display), 0, 0, 32, 32, 0, 0, 0);
    child := X.XCreateSimpleWindow(display, parent, 0, 0, 16, 16, 0, 0, 0);

    defer X.XDestroyWindow(display, child);
    defer X.XDestroyWindow(display, parent);
    types := string.["text/plain", "text/uri-list"];

    X.enable_drag_and_drop(child, types);
    check(Link.session.drop.accepted_types.count == 2);

    kind: X.Atom;
    bits: s32;
    count, remaining: u64;
    data: *u8;

    check(X.XGetWindowProperty(display, child, Link.session.dnd.type_list, 0, 2, 0, X.XA_ATOM,
                              *kind, *bits, *count, *remaining, *data) == 0);
    check(kind == X.XA_ATOM && bits == 32 && count == 2 && remaining == 0);
    native_types := cast(*X.Atom) data;

    check(native_types[0] == X.XInternAtom(display, "text/plain", 1));
    check(native_types[1] == X.XInternAtom(display, "text/uri-list", 1));
    X.XFree(data);

    for window: X.Window.[child, parent, X.XDefaultRootWindow(display)] {
        check(X.XGetWindowProperty(display, window, Link.session.dnd.aware, 0, 1, 0, X.XA_ATOM,
                                  *kind, *bits, *count, *remaining, *data) == 0);
        check(kind == X.XA_ATOM && bits == 32 && count == 1);
        check((cast(*u64) data).* == 5);
        X.XFree(data);
    }

    X.enable_drag_and_drop(child, string.[]);
    check(Link.session.drop.accepted_types.count == 0);
    check(X.XGetWindowProperty(display, child, Link.session.dnd.type_list, 0, 2, 0, X.XA_ATOM,
                              *kind, *bits, *count, *remaining, *data) == 0);
    check(kind == X.XA_ATOM && bits == 32 && count == 0 && remaining == 0);
    if data X.XFree(data);

    X.XSync(display, 0);
}

// Ours: checks our X11 module's helpers

//= exit 0
