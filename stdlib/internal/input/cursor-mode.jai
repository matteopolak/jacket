// Whether the program manages the mouse cursor itself, as `set_custom_cursor_handling` records. A program that handles the
// cursor itself keeps whatever cursor it set on a window; otherwise the window's cursor goes back to the default as the
// pointer moves over it, as on the other platforms.
custom_cursor := false;

// The windows whose cursor a library chose, as `Extensions/Desktop`'s `set_mouse_cursor` does. Their cursor stays as
// the pointer moves over them.
chosen: [..] u64;

keep_cursor :: (window: u64) {
    if is_kept(window) return;
    if !chosen.allocator.proc chosen.allocator = context.default_allocator;
    Basic.array_add(*chosen, window);
}

is_kept :: (window: u64) -> bool {
    for chosen if it == window return true;
    return false;
}

release_cursor :: (window: u64) {
    for chosen if it == window {
        remove it;
        break;
    }
}

#scope_module
Basic :: #import "Basic";
