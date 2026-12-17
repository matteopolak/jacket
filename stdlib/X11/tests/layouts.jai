// test: only(.LINUX)
// The declarations are the ones of the CPU they are compiled for: Xlib's records are made of `long` and pointers, so their
// sizes follow the word. The sizes are checked while compiling, so a check for another CPU (`jaic -check -target ...`)
// checks that CPU's declarations.
#import "Basic";
#import "X11";

// `XEvent` is a union padded to 24 `long`s, and `XID` is an `unsigned long`.
#assert size_of(XEvent) == 24 * size_of(*void);
#assert size_of(XID) == size_of(*void);
#assert size_of(Window) == size_of(*void) && size_of(Atom) == size_of(*void);
// `XAnyEvent` is an `int`, an `unsigned long`, a `Bool`, a pointer and a `Window`, each padded to the word.
#assert size_of(XAnyEvent) == 5 * size_of(*void);

main :: () {
    print("ok\n");
}

// Ours: X11 binding layout checked against the headers
//= stdout
//| ok
