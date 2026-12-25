// test: only(.WINDOWS)
// Ours: a window keeps the mouse while a button pressed in it is held, so a release outside it is reported
#assert OS == .WINDOWS, "mouse capture requires Windows";

#import "Basic";
#import "Window_Creation";
I :: #import "Input";
W :: #import "Windows";

GetCapture :: () -> W.HWND #foreign user32;
user32 :: #library,system "user32";

main :: () {
    window := create_window(200, 100, "jaic mouse capture");

    // Both buttons down, then up one at a time, as the message's low bits say.
    I.MyWindowProc(window, cast(u32) W.WM_LBUTTONDOWN, 0x1, 0);
    assert(GetCapture() == window, "a press did not capture the mouse");
    I.MyWindowProc(window, cast(u32) W.WM_RBUTTONDOWN, 0x3, 0);
    I.MyWindowProc(window, cast(u32) W.WM_LBUTTONUP, 0x2, 0);
    assert(GetCapture() == window, "the capture ended with a button still held");
    I.MyWindowProc(window, cast(u32) W.WM_RBUTTONUP, 0, 0);
    assert(GetCapture() == null, "the capture outlived the buttons");
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
