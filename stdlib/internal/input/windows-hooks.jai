// A seam for libraries that take a window's messages before `Input` does, such as one drawing its own title bar, whose
// maximize button must still press like a button of the program. `Input.update_window_events` sets it.
#scope_module
Windows :: #import "Windows";

#scope_export

// Records the left mouse button going down or up in `window`.
left_button: (window: Windows.HWND, down: bool);
