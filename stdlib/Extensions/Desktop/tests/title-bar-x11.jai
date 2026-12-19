// test: only(.LINUX)
// Ours: the window system keeps the title bar on X11, so an integrated title bar reserves nothing and its actions do nothing.
#load "../module.jai";
WC :: #import "Window_Creation";

main :: () {
    window := WC.create_window(320, 200, "title bar");

    assert(window != WT.INVALID_WINDOW);

    insets := set_integrated_title_bar(window, (window: WT.Window_Type, x: float, y: float) -> Window_Hit {
        return ifx y < 28 then Window_Hit.CAPTION else .CLIENT;
    });

    assert(insets.height == 0 && insets.left == 0 && insets.right == 0);

    after := get_title_insets(window);

    assert(after.height == 0 && after.left == 0 && after.right == 0);

    // The buttons of the window system's own bar do the work, so these leave the window as it was.
    window_action(window, .MINIMIZE);
    window_action(window, .TOGGLE_MAXIMIZE);
    update_events();
    assert(get_title_insets(window).height == 0);

    // A missing window, or a missing hit procedure, is refused before the platform is asked.
    assert(set_integrated_title_bar(WT.INVALID_WINDOW, (window: WT.Window_Type, x: float, y: float) -> Window_Hit {
        return .CLIENT;
    }).height == 0);
    assert(get_title_insets(WT.INVALID_WINDOW).height == 0);
    window_action(WT.INVALID_WINDOW, .CLOSE);
}

//= exit 0
