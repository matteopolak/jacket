// Split trees: splitting a leaf on any side as often as wanted, collapsing when a leaf goes, shares that survive a
// resize and a drag of the divider, saved shapes, and the zone a drop is in.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    // The ids of the leaves, left to right and top to bottom, as text: "0 2 1".
    order_of :: (tree: *Split_Tree) -> string {
        text: string;

        for split_leaves(tree) text = tprint("%1%2%", text, ifx it_index then " " else "", it);

        return text;
    }

    Shown :: struct {
        tree: Split_Tree;
        ui: UI_State;
    }

    show_tree :: (shown: *Shown, width: float, height: float) {
        shown.ui = headless(.{ width = width, height = height });

        mount(*shown.ui, shown, (shown: *Shown) {
            split_view(*shown.tree, shown, (shown: *Shown, leaf: int) {
                label(tprint("leaf %", leaf));
            });
        });

        frame_all(*shown.ui);
    }

    pane_of_leaf :: (shown: *Shown, leaf: int) -> UI_Rect {
        return find_label(*shown.ui, tprint("leaf %", leaf)).parent.rect;
    }

    // A tree of three leaves side by side at the given shares.
    ROW :: #string END
{"axis":"horizontal","ratio":0.6666667,"first":{"leaf":0},"second":{"axis":"horizontal","ratio":0.5,"first":{"leaf":1},"second":{"leaf":2}}}
END

    a_leaf_splits_on_every_side_without_limit :: () {
        tree := split_tree(0);

        defer free(*tree);

        expect(split_leaf(*tree, 0, .RIGHT, 1));
        expect_equal(order_of(*tree), "0 1");
        expect(split_leaf(*tree, 0, .LEFT, 2));
        expect_equal(order_of(*tree), "2 0 1");
        expect(split_leaf(*tree, 1, .BOTTOM, 3));
        expect(split_leaf(*tree, 1, .TOP, 4));
        expect(split_leaf(*tree, 3, .RIGHT, 5));
        expect_equal(order_of(*tree), "2 0 4 1 3 5");
        expect_equal(split_count(*tree), 6);

        for 6..40 expect(split_leaf(*tree, it - 1, ifx it % 2 then Drop_Zone.RIGHT else .BOTTOM, it));

        expect_equal(split_count(*tree), 41);
    } @test

    a_split_that_makes_no_sense_changes_nothing :: () {
        tree := split_tree(0);

        defer free(*tree);

        expect(!split_leaf(*tree, 0, .CENTER, 1));
        expect(!split_leaf(*tree, 7, .RIGHT, 1));
        expect(split_leaf(*tree, 0, .RIGHT, 1));
        expect(!split_leaf(*tree, 0, .RIGHT, 1)); // 1 is in the tree
        expect(!split_leaf(*tree, 0, .RIGHT, -1));
        expect_equal(order_of(*tree), "0 1");
    } @test

    removing_a_leaf_collapses_its_split :: () {
        tree := split_tree(0);

        defer free(*tree);

        split_leaf(*tree, 0, .RIGHT, 1);
        split_leaf(*tree, 1, .BOTTOM, 2);
        split_leaf(*tree, 2, .RIGHT, 3);

        expect_equal(split_remove(*tree, 3), 2); // the sibling takes the room
        expect_equal(order_of(*tree), "0 1 2");
        expect_near(split_share(*tree, 2), 0.5, 0.0001);

        expect_equal(split_remove(*tree, 1), 2);
        expect_equal(order_of(*tree), "0 2");

        expect_equal(split_remove(*tree, 0), 2);
        expect_equal(order_of(*tree), "2");
        expect_near(split_share(*tree, 2), 1.0, 0.0001);

        expect_equal(split_remove(*tree, 2), -1); // the last leaf stays
        expect_equal(split_remove(*tree, 9), -1);
        expect_equal(order_of(*tree), "2");
    } @test

    a_removed_leaf_gives_its_room_to_the_leaf_beside_it :: () {
        tree := split_tree(0);

        defer free(*tree);

        split_leaf(*tree, 0, .RIGHT, 1);
        split_leaf(*tree, 0, .RIGHT, 2); // 0 | 2 | 1 in one row, 0 and 2 in a nested split

        expect_equal(split_remove(*tree, 1), 2); // the last leaf of the split that was beside it
        expect_equal(split_remove(*tree, 2), 0);
    } @test

    shown_leaves_keep_their_shares_when_the_window_resizes :: () {
        shown: Shown;
        shown.tree = split_tree(0);
        defer free(*shown.tree);
        expect_equal(split_tree_load(*shown.tree, ROW, 3), "");
        show_tree(*shown, 900, 400);
        defer free(*shown.ui);

        bar := default_theme().divider_size;

        for width: float.[900, 1500, 600, 333] {
            resize(*shown.ui, width, 400);
            frame_all(*shown.ui);

            first := pane_of_leaf(*shown, 0);
            second := pane_of_leaf(*shown, 1);
            third := pane_of_leaf(*shown, 2);
            room := width - 2 * bar;

            // Two thirds of the row, then the other third split in two.
            expect_near(first.w, (width - bar) * 0.6666667, 1);
            expect_near(second.w, third.w, 1.5);
            expect_near(first.w + second.w + third.w + 2 * bar, width, 1.5);
            expect(room > 0);
        }
    } @test

    stacked_leaves_keep_their_shares_when_the_window_gets_taller :: () {
        shown: Shown;
        shown.tree = split_tree(0);
        defer free(*shown.tree);
        split_leaf(*shown.tree, 0, .BOTTOM, 1);
        show_tree(*shown, 500, 400);
        defer free(*shown.ui);

        resize(*shown.ui, 500, 800);
        frame_all(*shown.ui);

        expect_near(pane_of_leaf(*shown, 0).h, pane_of_leaf(*shown, 1).h, 1.5);
        expect(pane_of_leaf(*shown, 1).y > pane_of_leaf(*shown, 0).y);
    } @test

    dragging_a_divider_changes_the_share_and_a_resize_keeps_it :: () {
        shown: Shown;
        shown.tree = split_tree(0);
        defer free(*shown.tree);
        split_leaf(*shown.tree, 0, .RIGHT, 1);
        show_tree(*shown, 800, 300);
        defer free(*shown.ui);

        first := pane_of_leaf(*shown, 0);
        x := first.x + first.w + 2; // inside the divider
        y := first.y + 100;

        send_mouse_move(*shown.ui, x, y);
        send_mouse_down(*shown.ui);
        frame_all(*shown.ui);
        send_mouse_move(*shown.ui, x - 200, y);
        frame_all(*shown.ui);
        send_mouse_up(*shown.ui);
        frame_all(*shown.ui);

        bar := default_theme().divider_size;
        share := pane_of_leaf(*shown, 0).w / (800 - bar);

        expect_near(share, (400 - 200) / (800 - bar), 0.02);
        expect_near(split_share(*shown.tree, 0), share, 0.01);

        resize(*shown.ui, 1200, 300);
        frame_all(*shown.ui);

        expect_near(pane_of_leaf(*shown, 0).w / (1200 - bar), share, 0.01);
    } @test

    a_divider_stops_at_the_smallest_pane :: () {
        shown: Shown;
        shown.tree = split_tree(0);
        defer free(*shown.tree);
        split_leaf(*shown.tree, 0, .RIGHT, 1);
        show_tree(*shown, 800, 300);
        defer free(*shown.ui);

        first := pane_of_leaf(*shown, 0);
        x := first.x + first.w + 2;

        send_mouse_move(*shown.ui, x, 100);
        send_mouse_down(*shown.ui);
        frame_all(*shown.ui);
        send_mouse_move(*shown.ui, 5000, 100);
        frame_all(*shown.ui);
        send_mouse_up(*shown.ui);
        frame_all(*shown.ui);

        expect_near(pane_of_leaf(*shown, 1).w, SPLIT_MIN_PANE, 1.5);
    } @test

    splitting_and_removing_while_shown_builds_the_leaves_again :: () {
        shown: Shown;
        shown.tree = split_tree(0);
        defer free(*shown.tree);
        show_tree(*shown, 900, 600);
        defer free(*shown.ui);

        expect(find_label(*shown.ui, "leaf 1") == null);

        split_leaf(*shown.tree, 0, .RIGHT, 1);
        split_leaf(*shown.tree, 1, .BOTTOM, 2);
        split_leaf(*shown.tree, 0, .TOP, 3);
        frame_all(*shown.ui);

        expect(pane_of_leaf(*shown, 1).x > pane_of_leaf(*shown, 0).x);
        expect(pane_of_leaf(*shown, 2).y > pane_of_leaf(*shown, 1).y);
        expect(pane_of_leaf(*shown, 3).y < pane_of_leaf(*shown, 0).y);
        expect_near(pane_of_leaf(*shown, 1).h, pane_of_leaf(*shown, 2).h, 1.5);

        split_remove(*shown.tree, 1);
        frame_all(*shown.ui);

        expect(find_label(*shown.ui, "leaf 1") == null);
        expect_near(pane_of_leaf(*shown, 2).w, pane_of_leaf(*shown, 0).w, 1.5); // 2 took the room of 1
    } @test

    the_shape_round_trips_through_json :: () {
        tree := split_tree(0);

        defer free(*tree);
        expect_equal(split_tree_load(*tree, ROW, 3), "");

        text := split_tree_save(*tree);

        defer free(text);

        other := split_tree(0);

        defer free(*other);
        expect_equal(split_tree_load(*other, text, 3), "");

        again := split_tree_save(*other);

        defer free(again);

        expect_equal(again, text);
        expect_equal(order_of(*other), "0 1 2");
        expect_near(split_share(*other, 0), 0.6666667, 0.0001);
        expect_near(split_share(*other, 2), 0.5, 0.0001);
    } @test

    a_bad_shape_is_refused_and_changes_nothing :: () {
        tree := split_tree(0);

        defer free(*tree);
        split_leaf(*tree, 0, .RIGHT, 1);

        expect(split_tree_load(*tree, "[]", 4) != "");
        expect(split_tree_load(*tree, "{\"leaf\":4}", 4) != ""); // not an id
        expect(split_tree_load(*tree, "{\"leaf\":-1}", 4) != "");
        expect(split_tree_load(*tree, "{\"axis\":\"horizontal\",\"first\":{\"leaf\":1},\"second\":{\"leaf\":1}}", 4) != ""); // twice
        expect(split_tree_load(*tree, "{\"axis\":\"diagonal\",\"first\":{\"leaf\":1},\"second\":{\"leaf\":2}}", 4) != "");
        expect(split_tree_load(*tree, "{\"axis\":\"vertical\",\"first\":{\"leaf\":1}}", 4) != "");
        expect(split_tree_load(*tree, "not json", 4) != "");
        expect_equal(order_of(*tree), "0 1");
    } @test

    a_ratio_outside_the_range_is_brought_in :: () {
        tree := split_tree(0);
        defer free(*tree);

        expect_equal(split_tree_load(*tree, "{\"axis\":\"vertical\",\"ratio\":7,\"first\":{\"leaf\":0},\"second\":{\"leaf\":1}}", 2), "");
        expect_near(split_share(*tree, 0), 0.95, 0.0001);
    } @test

    a_drop_is_in_the_zone_it_is_nearest_to :: () {
        rect := UI_Rect.{ 100, 50, 400, 200 };

        zone, taken := drop_zone_in(rect, 110, 150);

        expect(zone == .LEFT);
        expect_near(taken.w, 200.0, 0.001);
        expect_near(taken.x, 100.0, 0.001);

        zone, taken = drop_zone_in(rect, 490, 150);
        expect(zone == .RIGHT);
        expect_near(taken.x, 300.0, 0.001);

        zone, taken = drop_zone_in(rect, 300, 60);
        expect(zone == .TOP);
        expect_near(taken.h, 100.0, 0.001);

        zone, taken = drop_zone_in(rect, 300, 245);
        expect(zone == .BOTTOM);
        expect_near(taken.y, 150.0, 0.001);

        zone, taken = drop_zone_in(rect, 300, 150);
        expect(zone == .CENTER);
        expect_near(taken.w, 400.0, 0.001);

        zone, taken = drop_zone_in(rect, 101, 51); // the corner: left wins
        expect(zone == .LEFT);
    } @test
}
