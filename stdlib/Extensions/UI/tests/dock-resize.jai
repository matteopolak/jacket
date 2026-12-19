// The dock keeps the sizes of the side panes when the window resizes; the central pane takes the change.
// Ours: dock split sizing: fixed sides, flexible central pane, proportional shrink, nesting, saved layouts.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    COLUMNS :: #string END
{"areas":[{"root":{"axis":"horizontal","ratio":0.2,
 "first":{"tabs":["left"]},
 "second":{"axis":"horizontal","ratio":0.7,"first":{"tabs":["center"]},"second":{"tabs":["right"]}}}}]}
END

    NESTED :: #string END
{"areas":[{"root":{"axis":"horizontal","ratio":0.2,
 "first":{"tabs":["left"]},
 "second":{"axis":"horizontal","ratio":0.7,
  "first":{"axis":"vertical","ratio":0.7,"first":{"tabs":["center"]},"second":{"tabs":["bottom"]}},
  "second":{"tabs":["right"]}}}}]}
END

    SIDE :: 60.0; // the smallest a side pane gets

    CENTER :: 200.0; // the smallest the central pane gets before the sides shrink

    Window :: struct {
        ui: UI_State;
        dock: *Dock;
    }

    open_window :: (window: *Window, layout: string, width: float, height: float, central := "center") {
        window.ui = headless(.{ width = width, height = height });
        window.dock = create_dock(*window.ui);

        for id: string.["left", "center", "right", "bottom"] {
            dock_pane(window.dock, id, id, window, (w: *Window) {});
        }

        dock_central(window.dock, central);

        mount(*window.ui, window.dock, (d: *Dock) {
            dock_view(d);
        });

        expect_equal(dock_load(window.dock, layout), "");
        frame_all(*window.ui);
    }

    // The pane of the group that shows the tab `name`: the direct child of its split.
    pane_of :: (window: *Window, name: string) -> *Node {
        node := find(*window.ui, .{ text = name });

        expect(node != null);

        while node.parent && node.parent.role != .SPLIT node = node.parent;

        return node;
    }

    resized :: (window: *Window, width: float, height: float) {
        resize(*window.ui, width, height);
        frame_all(*window.ui);
    }

    sides_keep_their_size_while_the_center_takes_the_change :: () {
        window: Window;

        open_window(*window, COLUMNS, 1000, 600);
        defer free(*window.ui);

        left := pane_of(*window, "left").rect.w;
        right := pane_of(*window, "right").rect.w;
        center := pane_of(*window, "center").rect.w;

        expect(left > 150 && right > 150);

        resized(*window, 1600, 600);
        expect_near(pane_of(*window, "left").rect.w, left, 0.5);
        expect_near(pane_of(*window, "right").rect.w, right, 0.5);
        expect_near(pane_of(*window, "center").rect.w, center + 600, 0.5);

        resized(*window, 800, 600);
        expect_near(pane_of(*window, "left").rect.w, left, 0.5);
        expect_near(pane_of(*window, "right").rect.w, right, 0.5);
        expect_near(pane_of(*window, "center").rect.w, center - 200, 0.5);

        resized(*window, 1000, 600);
        expect_near(pane_of(*window, "center").rect.w, center, 0.5);
    } @test

    sides_shrink_in_proportion_once_the_center_is_at_its_smallest :: () {
        window: Window;

        open_window(*window, COLUMNS, 1000, 600);
        defer free(*window.ui);

        left := pane_of(*window, "left").rect.w;
        right := pane_of(*window, "right").rect.w;
        bar := default_theme().divider_size;

        resized(*window, 500, 600);

        small_left := pane_of(*window, "left").rect.w;
        small_right := pane_of(*window, "right").rect.w;

        expect_near(pane_of(*window, "center").rect.w, CENTER, 0.5);
        expect_near(small_left + small_right + CENTER + 2 * bar, 500, 0.5);
        expect(small_left < left && small_right < right);

        // Each gave up the same share of what it had above its smallest.
        expect_near((small_left - SIDE) / (left - SIDE), (small_right - SIDE) / (right - SIDE), 0.01);

        resized(*window, 200, 600);
        expect_near(pane_of(*window, "left").rect.w, SIDE, 0.5);
        expect_near(pane_of(*window, "right").rect.w, SIDE, 0.5);

        resized(*window, 1000, 600);
        expect_near(pane_of(*window, "left").rect.w, left, 0.5);
        expect_near(pane_of(*window, "right").rect.w, right, 0.5);
    } @test

    nested_splits_keep_the_side_panes_in_both_directions :: () {
        window: Window;

        open_window(*window, NESTED, 1000, 600);
        defer free(*window.ui);

        left := pane_of(*window, "left").rect.w;
        right := pane_of(*window, "right").rect.w;
        bottom := pane_of(*window, "bottom").rect.h;
        center := pane_of(*window, "center").rect;

        resized(*window, 1400, 900);
        expect_near(pane_of(*window, "left").rect.w, left, 0.5);
        expect_near(pane_of(*window, "right").rect.w, right, 0.5);
        expect_near(pane_of(*window, "bottom").rect.h, bottom, 0.5);
        expect_near(pane_of(*window, "center").rect.w, center.w + 400, 0.5);
        expect_near(pane_of(*window, "center").rect.h, center.h + 300, 0.5);

        resized(*window, 700, 450);
        expect_near(pane_of(*window, "left").rect.w, left, 0.5);
        expect_near(pane_of(*window, "bottom").rect.h, bottom, 0.5);
        expect_near(pane_of(*window, "center").rect.w, center.w - 300, 0.5);
    } @test

    without_a_central_pane_the_larger_side_takes_the_change :: () {
        window: Window;

        open_window(*window, COLUMNS, 1000, 600, central = "");
        defer free(*window.ui);

        left := pane_of(*window, "left").rect.w;
        center := pane_of(*window, "center").rect.w;

        resized(*window, 1300, 600);
        expect_near(pane_of(*window, "left").rect.w, left, 0.5);
        expect(pane_of(*window, "center").rect.w > center + 250);
    } @test

    a_dragged_size_is_kept_and_saved :: () {
        window: Window;

        open_window(*window, COLUMNS, 1000, 600);
        defer free(*window.ui);

        left := pane_of(*window, "left");
        before := left.rect.w;
        x := left.rect.x + left.rect.w + 2; // inside the divider
        y := left.rect.y + 100;

        send_mouse_move(*window.ui, x, y);
        send_mouse_down(*window.ui);
        frame_all(*window.ui);
        send_mouse_move(*window.ui, x + 80, y);
        frame_all(*window.ui);
        send_mouse_up(*window.ui);
        frame_all(*window.ui);

        dragged := pane_of(*window, "left").rect.w;

        expect_near(dragged, before + 80, 2);

        resized(*window, 1300, 600);
        expect_near(pane_of(*window, "left").rect.w, dragged, 0.5);

        text := dock_save(window.dock);

        defer free(text);

        expect(contains_text(text, "\"size\""));
        expect(!contains_text(text, "\"ratio\""));

        // The saved sizes come back as they were, wherever the window is when they load.
        right := pane_of(*window, "right").rect.w;

        resized(*window, 900, 600);
        expect_equal(dock_load(window.dock, text), "");
        frame_all(*window.ui);
        expect_near(pane_of(*window, "left").rect.w, dragged, 0.5);
        expect_near(pane_of(*window, "right").rect.w, right, 0.5);
    } @test

    an_older_layout_with_ratios_is_sized_from_them :: () {
        window: Window;

        open_window(*window, COLUMNS, 1000, 600);
        defer free(*window.ui);

        bar := default_theme().divider_size;

        expect_near(pane_of(*window, "left").rect.w, 0.2 * (1000 - bar), 1);

        text := dock_save(window.dock);

        defer free(text);

        expect(contains_text(text, "\"flex\":\"second\""));
    } @test

    VERTICAL :: #string END
{"areas":[{"root":{"axis":"vertical","ratio":0.7,"first":{"tabs":["center"]},"second":{"tabs":["bottom"]}}}]}
END

    sizes_come_from_the_docks_own_room_below_a_menu_and_toolbar :: () {
        window: Window;

        window.ui = headless(.{ width = 800, height = 600 });
        defer free(*window.ui);

        window.dock = create_dock(*window.ui);

        for id: string.["left", "center", "right", "bottom"] {
            dock_pane(window.dock, id, id, *window, (w: *Window) {});
        }

        dock_central(window.dock, "center");

        mount(*window.ui, window.dock, (d: *Dock) {
            for column(.{ grow = 1 }) {
                _ := begin_container(.VERTICAL, .GROUP, .{ height = 90 }); // a menu bar and a toolbar
                label("menu");
                end_container(context.ui);
                dock_view(d);
            }
        });

        expect_equal(dock_load(window.dock, VERTICAL), "");

        for 1..4 frame_all(*window.ui);

        bar := default_theme().divider_size;
        room := 600.0 - 90.0;

        expect_near(pane_of(*window, "bottom").rect.h, 0.3 * (room - bar), 1);
        expect_near(pane_of(*window, "center").rect.h + bar + pane_of(*window, "bottom").rect.h, room, 1);
    } @test
}
