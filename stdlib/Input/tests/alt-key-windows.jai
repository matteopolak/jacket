// test: only(.WINDOWS)
// Ours: Alt or F10 on its own opens no menu in a window without a menu bar, so the keys after it reach the program
#assert OS == .WINDOWS, "native Windows menus require Windows";

#import "Basic";
#import "Window_Creation";
I :: #import "Input";
W :: #import "Windows";

menus_opened: int;

// The library's window procedure, with a count of the menus opened. A menu is closed at once: it holds the program.
count_menus :: (window: W.HWND, message: u32, wParam: W.WPARAM, lParam: W.LPARAM) -> s64 #c_call {
    if message == W.WM_ENTERMENULOOP {
        menus_opened += 1;
        W.PostMessageW(window, cast(u32) W.WM_CANCELMODE, 0, 0);
    }

    return I.MyWindowProc(window, message, wParam, lParam);
}

main :: () {
    window := create_window(200, 100, "jaic alt key");

    W.SetWindowLongPtrW(window, W.GWLP_WNDPROC, cast(s64) cast(*void) count_menus);
    W.SendMessageW(window, cast(u32) W.WM_SYSCOMMAND, W.SC_KEYMENU, 0);
    assert(menus_opened == 0, "the window's own menu opened");
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
