#scope_module
// The window system keeps its own title bar on X11, so there is nothing to reserve and no button to answer.
integrate_title_bar :: (window: X11.Window, hit: Window_Hit_Proc) -> Title_Insets {
    return .{};
}

perform_window_action :: (window: X11.Window, action: Window_Action) {}

forget_title_bar :: (window: X11.Window) {}

current_title_insets :: (window: X11.Window) -> Title_Insets {
    return .{};
}
