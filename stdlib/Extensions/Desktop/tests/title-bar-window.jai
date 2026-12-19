// test: only(.MACOS) serial
// Ours: an integrated title bar reserves room for the traffic lights, and none in full screen.
#load "../module.jai";
WC :: #import "Window_Creation";

wait_for :: (window: WT.Window_Type, full: bool) -> bool {
    for 1..400 {
        update_events();
        if ((result_message(window, "styleMask", u64) & FULL_SCREEN) != 0) == full return true;
        Basic.sleep_milliseconds(25);
    }

    return false;
}

main :: () {
    begin_desktop_events();
    window := WC.create_window(640, 400, "title bar test", 50, 100);

    assert(window != null);
    defer close_window(window);

    insets := set_integrated_title_bar(window, (window: WT.Window_Type, x: float, y: float) -> Window_Hit {
        return ifx y < 28 then Window_Hit.CAPTION else .CLIENT;
    });

    assert(insets.left > 40 && insets.height >= 20);
    assert(get_title_insets(window).left == insets.left);

    nothing: *void;

    argument_message(window, "toggleFullScreen:", nothing);
    assert(wait_for(window, true), "the window never entered full screen");
    assert(get_title_insets(window).left == 0);

    // The system ignores a toggle while it animates.
    for 1..100 {
        update_events();
        Basic.sleep_milliseconds(30);
    }

    argument_message(window, "toggleFullScreen:", nothing);
    assert(wait_for(window, false), "the window never left full screen");
    assert(get_title_insets(window).left == insets.left);
}

//= exit 0
