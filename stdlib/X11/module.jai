// Bindings to Xlib, the X Window System client library, with helpers for windows, clipboard data, drag and
// drop, and message boxes.
//
// Open the connection with `XOpenDisplay`, or call [init_global_display] to open the one the helpers share.
// Windows from `XCreateWindow` or [x_toolkit_create_simple_window] receive events through `XNextEvent`.

#assert OS == .LINUX, "X11 requires its documented native platform";

// The declarations are the recipe's; `jacket dep add x11@<version>` changes their version.
using Declarations :: #import "Extensions/Bindings/X11";

#load "helpers.jai";
#load "wrappers.jai";

#scope_module
Link :: #import "internal/window/x11-link";
