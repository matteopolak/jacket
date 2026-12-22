// test: only(.WINDOWS) serial
// Ours: `set_window_rect` gives the drawing area the rectangle asked for, with the system's frame and with an
// integrated title bar, which leaves the window none.
#load "../module.jai";
WC :: #import "Window_Creation";

check :: (window: WT.Window_Type, x: int, y: int, width: int, height: int) {
    set_window_rect(window, x, y, width, height);
    update_events();

    got_x, got_y, got_width, got_height, ok := get_window_rect(window);

    assert(ok && got_x == x && got_y == y && got_width == width && got_height == height,
           Basic.tprint("asked for % % % %, got % % % %", x, y, width, height, got_x, got_y, got_width, got_height));
}

main :: () {
    window := WC.create_window(320, 200, "window rect");

    assert(window != WT.INVALID_WINDOW);
    update_events();
    check(window, 120, 110, 400, 300);

    insets := set_integrated_title_bar(window, (window: WT.Window_Type, x: float, y: float) -> Window_Hit {
        return ifx y < 28 then Window_Hit.CAPTION else .CLIENT;
    });

    assert(insets.height > 0);
    update_events();
    check(window, 150, 130, 420, 260);
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
