// AppKit windows, panels and cursors on macOS, as classes to call through `Objective_C`.
//
// [NSWindow] covers creating and configuring a window, [NSOpenPanel] and [NSSavePanel] the file dialogs, and
// [NSCursor] the mouse cursor. [NSApplicationMain] starts the application's main loop.

#assert OS == .MACOS, "Objective_C/AppKit requires macOS";

#load "classes.jai";

#load "generated.jai";

// `NSApp`, `NSApplicationMain`, `NSApplicationLoad`, `NSDefaultRunLoopMode` and `NSPasteboardTypeFileURL`, generated from the SDK.
#load "symbols.jai";
