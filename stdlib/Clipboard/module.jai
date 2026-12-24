// Reads and writes the system clipboard: text with [os_clipboard_get_text] and
// [os_clipboard_set_text], images with [os_clipboard_set_bitmap]. On Linux it uses X11, and each
// procedure has an overload that takes the X11 window to act for.
//
// Text another program left that cannot be read, such as an image or bytes that are not UTF-8, is
// logged and read as an empty string. A failed write fails an `assert`.
//
// ```jai,only(linux, macos, windows) no_run
// os_clipboard_set_text("copied");
// text := os_clipboard_get_text();
// assert(text == "copied");
// free(text);
// ```

#load "unreadable.jai";

#if OS == .MACOS {
    #load "cocoa.jai";
} else #if OS == .WINDOWS {
    #load "win32.jai";
} else #if OS == .LINUX {
    #load "linux.jai";
} else {
    #assert false, "Clipboard requires macOS, Windows or Linux/X11";
}

#scope_module
#import "Basic";
