// The standard library's `X11` is the version the project adds, not the default one.

#import "Basic";
#import "X11";

Library :: #import "Extensions/Bindings/X11";

main :: () {
    #assert type_of(XOpenDisplay) == type_of(Library.XOpenDisplay);
    #assert type_of(XEvent) == type_of(Library.XEvent);

    print("ok\n");
}

// Ours: checks our own recipes
