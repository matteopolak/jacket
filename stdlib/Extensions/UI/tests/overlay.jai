// The overlay layer: popups placed against an anchor, dismissed by outside clicks and Escape, drawn on top.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Overlay_Probe :: struct {
        ui: UI_State;
        clicks: int;
        closes: int;
        popup: Popup;
    }

    overlay_start :: (probe: *Overlay_Probe, width: float = 300, height: float = 200) {
        probe.ui = headless(.{ width = width, height = height });

        mount(*probe.ui, probe, (p: *Overlay_Probe) {
            for column(.{ padding = 10, gap = 10 }) {
                button("Under", .{ on_click = handler(p, (p: *Overlay_Probe) {
                    p.clicks += 1;
                }) });
            }
        });
        frame(*probe.ui);
    }

    open_hello :: (probe: *Overlay_Probe, anchor: UI_Rect, options: Popup_Options = .{}) {
        probe.popup = popup(*probe.ui, anchor, probe, (p: *Overlay_Probe) {
            label("Hello");
        }, options);
        frame(*probe.ui);
    }

    popups_sit_below_their_anchor_and_stay_in_the_window :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        open_hello(*probe, .{ 20, 30, 40, 10 });

        hello := find_label(*probe.ui, "Hello");

        expect(hello.rect.y >= 40);
        expect(hello.rect.x >= 20);
        expect(is_open(probe.popup));
        expect_equal(open_popup_count(*probe.ui), 1);

        // Near the right and bottom edges it flips and slides to fit.
        close_popup(probe.popup);
        open_hello(*probe, .{ 290, 195, 10, 5 });
        hello = find_label(*probe.ui, "Hello");
        node := popup_node(probe.popup);

        expect(node.rect.x + node.rect.w <= 300);
        expect(node.rect.y + node.rect.h <= 195);
        expect(hello.rect.y < 195);
    } @test

    at_point_popups_open_at_the_point :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        open_hello(*probe, .{ 50, 60, 0, 0 }, .{ placement = .AT_POINT });
        node := popup_node(probe.popup);

        expect_equal(node.rect.x, 50.0);
        expect_equal(node.rect.y, 60.0);
    } @test

    popups_are_drawn_after_the_tree :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        open_hello(*probe, .{ 0, 0, 1, 1 }, .{ placement = .AT_POINT });

        under := find_label(*probe.ui, "Under");
        hello := find_label(*probe.ui, "Hello");

        expect(hello.cmd_start > under.cmd_start);
        expect(hello.cmd_start == probe.ui.draw.cmds.count - hello.cmds.count || hello.cmd_start > 0);
    } @test

    a_click_outside_closes_and_is_not_delivered :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        open_hello(*probe, .{ 150, 100, 10, 10 }, .{ on_close = handler(*probe, (p: *Overlay_Probe) {
            p.closes += 1;
        }) });

        click(*probe.ui, find_label(*probe.ui, "Under"));
        frame(*probe.ui);

        expect(!is_open(probe.popup));
        expect_equal(probe.clicks, 0);
        expect_equal(probe.closes, 1);
        expect(find_label(*probe.ui, "Hello") == null);

        // With nothing open the button works again.
        click(*probe.ui, find_label(*probe.ui, "Under"));
        frame(*probe.ui);
        expect_equal(probe.clicks, 1);
        expect_equal(probe.closes, 1);
    } @test

    a_click_inside_keeps_it_open :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        open_hello(*probe, .{ 150, 100, 10, 10 });
        click(*probe.ui, find_label(*probe.ui, "Hello"));
        frame(*probe.ui);

        expect(is_open(probe.popup));
    } @test

    escape_closes_the_newest_popup_only :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        open_hello(*probe, .{ 150, 100, 10, 10 });
        first := probe.popup;

        open_hello(*probe, .{ 100, 100, 10, 10 });
        second := probe.popup;

        send_key(*probe.ui, .ESCAPE);
        frame(*probe.ui);
        expect(is_open(first));
        expect(!is_open(second));

        send_key(*probe.ui, .ESCAPE);
        frame(*probe.ui);
        expect(!is_open(first));
        expect_equal(open_popup_count(*probe.ui), 0);
    } @test

    keys_that_a_popup_captures_do_not_reach_the_focus :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        click(*probe.ui, find_label(*probe.ui, "Under"));
        frame(*probe.ui);
        expect_equal(probe.clicks, 1);

        open_hello(*probe, .{ 150, 100, 10, 10 }, .{ captures_keys = true });
        send_key(*probe.ui, .ENTER);
        frame(*probe.ui);
        expect_equal(probe.clicks, 1);

        close_all_popups(*probe.ui);
        frame(*probe.ui);
        send_key(*probe.ui, .ENTER);
        frame(*probe.ui);
        expect_equal(probe.clicks, 2);
    } @test

    closing_frees_what_the_popup_built :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        before := probe.ui.stats.nodes_destroyed;

        open_hello(*probe, .{ 150, 100, 10, 10 });
        close_popup(probe.popup);
        frame(*probe.ui);

        expect(probe.ui.stats.nodes_destroyed > before);
        expect_equal(probe.ui.overlays.count, 0);

        // A stale handle is harmless.
        close_popup(probe.popup);
        expect(!is_open(probe.popup));
        expect(popup_node(probe.popup) == null);
    } @test

    // Ours: a popup that another's `on_close` opens is new: what closed the old one does not reach it.
    a_popup_opened_on_close_stays_open :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        reopen := handler(*probe, (p: *Overlay_Probe) {
            p.closes += 1;
            if p.closes == 1 p.popup = popup(*p.ui, .{ 20, 30, 40, 10 }, p, (p: *Overlay_Probe) {
                label("Again");
            });
        });

        open_hello(*probe, .{ 20, 30, 40, 10 }, .{ on_close = reopen });
        click_at(*probe.ui, 280, 190);
        frame(*probe.ui);
        expect_equal(probe.closes, 1);
        expect_equal(open_popup_count(*probe.ui), 1);

        close_all_popups(*probe.ui);
        frame(*probe.ui);
        probe.closes = 0;
        open_hello(*probe, .{ 20, 30, 40, 10 }, .{ on_close = reopen });
        close_all_popups(*probe.ui);
        frame(*probe.ui);
        expect_equal(open_popup_count(*probe.ui), 1);
    } @test

    a_popup_left_open_is_freed_with_the_ui :: () {
        probe: Overlay_Probe;
        overlay_start(*probe);
        open_hello(*probe, .{ 150, 100, 10, 10 });
        free(*probe.ui);
    } @test

    a_popup_can_close_itself_from_a_click :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        probe.popup = popup(*probe.ui, .{ 150, 100, 10, 10 }, *probe, (p: *Overlay_Probe) {
            button("Done", .{ on_click = handler(p, (p: *Overlay_Probe) {
                close_popup(p.popup);
            }) });
        });
        frame(*probe.ui);

        click(*probe.ui, find_label(*probe.ui, "Done"));
        frame(*probe.ui);
        expect(!is_open(probe.popup));
        expect(find_label(*probe.ui, "Done") == null);
    } @test

    // Input waiting in one frame follows the close: nothing reaches a popup an earlier event closed.
    a_closed_popup_gets_none_of_the_input_queued_after_it :: () {
        probe: Overlay_Probe;

        overlay_start(*probe);
        defer free(*probe.ui);

        probe.popup = popup(*probe.ui, .{ 150, 100, 10, 10 }, *probe, (p: *Overlay_Probe) {
            button("Done", .{ on_click = handler(p, (p: *Overlay_Probe) {
                p.closes += 1;
                close_popup(p.popup);
            }) });
        });
        frame(*probe.ui);

        node := find_label(*probe.ui, "Done");

        send_mouse_move(*probe.ui, node.rect.x + node.rect.w / 2, node.rect.y + node.rect.h / 2);
        send_mouse_down(*probe.ui);
        send_mouse_up(*probe.ui);
        send_mouse_down(*probe.ui);
        send_mouse_up(*probe.ui);
        send_key(*probe.ui, .ENTER);
        frame(*probe.ui);

        expect_equal(probe.closes, 1);
        expect(!is_open(probe.popup));
    } @test
}
