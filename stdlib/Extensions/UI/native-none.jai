// Systems without a native window backend in the UI (Android, whose one window belongs to `Extensions/Android_App`): a
// window the UI would open itself cannot be made, so `open_window` returns no window.

#scope_module

open_native :: (owner: *UI_State, win: *UI_Window, options: Window_Options) -> bool {
    return false;
}

// The window calls the UI makes of the desktop systems' window backend. The system owns the window here, so the UI has
// nothing to move, resize, hide or close itself.
close_window :: (window: Window_Type) {}

detach_text_input :: (window: Window_Type) {}

set_window_rect :: (window: Window_Type, x: int, y: int, width: int, height: int) {}

window_action :: (window: Window_Type, action: Window_Action) {}
