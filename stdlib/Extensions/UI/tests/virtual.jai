// `virtual_list`: only the rows in view exist, and the list behaves as if all of them did.
// Nothing here measures time; node counts and `ui.stats` say what a frame did.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    // The state of a list: how many rows, which one is picked, and the key of each row.
    Rows :: struct {
        count: *Signal(int);
        picked: *Signal(u64);
        ids: [..] u64; // when set, the key of row i is ids[i]; otherwise it is i + 1
        list: *Node;
        row_height: float;
        built: int; // how many times the row procedure ran
        texts: [..] *Signal(string);
    }

    rows_count :: (r: *Rows) -> int {
        return get(r.count);
    }

    rows_key :: (r: *Rows, index: int) -> u64 {
        if r.ids.count return r.ids[index];
        return cast(u64) index + 1;
    }

    // One row: a button the user can focus, which shows whether it is the picked one.
    rows_row :: (r: *Rows, item: *Each_Item) {
        r.built += 1;

        data := scoped_new(Row_Data);
        data.rows = r;
        data.key = item.key;

        picked := memo(data, (row: *Row_Data) -> bool {
            return get(row.rows.picked) == row.key;
        });

        for row(.{ gap = 4 }) {
            list_item(tprint("row %", item.key), picked);
            button(tprint("go %", item.key), .{ on_click = handler(data, (row: *Row_Data) {
                set(row.rows.picked, row.key);
            }) });
        }
    }

    Row_Data :: struct {
        rows: *Rows;
        key: u64;
    }

    rows_build :: (r: *Rows) {
        r.count = signal(10000);
        r.picked = signal(cast(u64) 0);

        for column() {
            r.list = virtual_list(r, rows_count, rows_key, rows_row, .{ row_height = r.row_height });
        }
    }

    // Mount the list into `ui`, which must stay where it is.
    start_rows :: (ui: *UI_State, r: *Rows, row_height: float = 30) {
        r.row_height = row_height;
        ui.* = headless(.{ width = 300, height = 220 });
        mount(ui, r, rows_build);
        frame(ui);
    }

    scroll_the_list :: (ui: *UI_State, amount: float) {
        send_mouse_move(ui, 20, 20);
        send_scroll(ui, 0, amount);
        frame(ui);
    }

    live_rows :: (ui: *UI_State) -> int {
        return ui.stats.nodes_created - ui.stats.nodes_destroyed;
    }

    a_virtual_list_builds_only_the_rows_in_view :: () {
        r: Rows;
        ui: UI_State;

        start_rows(*ui, *r);

        defer free(*ui);
        defer array_free(r.ids);

        // 220 points of 30 is eight rows (the last one partly), and three more below.
        expect(find_label(*ui, "row 1") != null);
        expect(find_label(*ui, "row 11") != null);
        expect(find_label(*ui, "row 12") == null);
        expect(find_label(*ui, "row 5000") == null);
        expect(live_rows(*ui) < 100);
    } @test

    the_scroll_extent_is_the_whole_list :: () {
        r: Rows;
        ui: UI_State;

        start_rows(*ui, *r);

        defer free(*ui);
        defer array_free(r.ids);

        expect_equal(r.list.content.y, 300000.0);

        set(r.count, 20000);
        frame(*ui);
        expect_equal(r.list.content.y, 600000.0);

        // The wheel can reach the last row and no further.
        scroll_the_list(*ui, 100000000);
        expect_equal(r.list.scroll_y, 600000.0 - 220.0);
        expect(find_label(*ui, "row 20000") != null);
        expect(find_label(*ui, "row 1") == null);
    } @test

    scrolling_builds_the_rows_that_arrive_and_disposes_the_ones_that_leave :: () {
        r: Rows;
        ui: UI_State;

        start_rows(*ui, *r);

        defer free(*ui);
        defer array_free(r.ids);

        before := live_rows(*ui);
        first_row := find_label(*ui, "row 10");

        reset_stats(*ui);
        scroll_the_list(*ui, 150); // five rows: rows 12 to 16 arrive, rows 1 and 2 leave

        expect(find_label(*ui, "row 1") == null);
        expect(find_label(*ui, "row 3") != null);
        expect(find_label(*ui, "row 10") == first_row); // the same node: it stayed in view
        expect(find_label(*ui, "row 16") != null);
        expect_equal(ui.stats.nodes_created, 5 * 4); // each row: a column, a row, a list item and a button
        expect_equal(ui.stats.nodes_destroyed, 2 * 4);
        expect_equal(live_rows(*ui), 3 * 4);
        expect(before > 0);

        scroll_the_list(*ui, 30 * 1000);
        expect(find_label(*ui, "row 10") == null);
        expect(find_label(*ui, "row 1010") != null);
        expect(find_label(*ui, "row 1004") != null);
    } @test

    a_page_of_scrolling_touches_a_constant_number_of_nodes :: () {
        counts: [3] int;

        for size, i: int.[100, 10000, 100000] {
            r: Rows;
            ui: UI_State;

            start_rows(*ui, *r);

            set(r.count, size);
            frame(*ui);

            reset_stats(*ui);
            scroll_the_list(*ui, 210); // one page

            counts[i] = ui.stats.nodes_created + ui.stats.nodes_arranged + ui.stats.nodes_painted;
            expect(counts[i] > 0);

            free(*ui);
            array_free(r.ids);
        }

        expect_equal(counts[1], counts[2]);
        expect_equal(counts[0], counts[2]);
    } @test

    rows_follow_their_keys_when_the_list_changes :: () {
        r: Rows;
        ui: UI_State;

        start_rows(*ui, *r);

        defer free(*ui);
        defer array_free(r.ids);

        for 0..9999 array_add(*r.ids, cast(u64) it + 1);

        row_five := find_label(*ui, "row 5");
        row_six := find_label(*ui, "row 6");

        // A new row at the front moves every row down one place.
        array_insert_at(*r.ids, 777777, 0);
        set(r.count, r.ids.count);

        reset_stats(*ui);
        frame(*ui);

        expect_equal(find_label(*ui, "row 5"), row_five);
        expect_equal(find_label(*ui, "row 6"), row_six);
        expect(find_label(*ui, "row 777777") != null);
        expect(row_six.rect.y > row_five.rect.y);
        expect(ui.stats.nodes_created <= 3 * 2); // the new row at the top, and one more at the bottom
    } @test

    focus_and_selection_stay_with_a_row_when_it_scrolls_out_and_back :: () {
        r: Rows;
        ui: UI_State;

        start_rows(*ui, *r);

        defer free(*ui);
        defer array_free(r.ids);

        // Pick row 3 and focus its button.
        click(*ui, find_label(*ui, "go 3"));
        frame(*ui);
        expect_equal(peek(r.picked), 3);
        expect_equal(ui.focus.label, "go 3");

        scroll_the_list(*ui, 30 * 2000);
        expect(find_label(*ui, "row 3") == null);
        expect(ui.focus == null);
        expect_equal(peek(r.picked), 3);

        scroll_the_list(*ui, -30 * 2000);
        expect(find_label(*ui, "row 3") != null);
        expect_equal(find_label(*ui, "row 3").value, "selected");
        expect(ui.focus != null);
        expect_equal(ui.focus.label, "go 3");
    } @test

    focus_is_not_taken_from_where_the_user_put_it :: () {
        r: Rows;
        ui: UI_State;

        start_rows(*ui, *r);

        defer free(*ui);
        defer array_free(r.ids);

        click(*ui, find_label(*ui, "go 3"));
        frame(*ui);
        scroll_the_list(*ui, 30 * 2000);

        other := find_label(*ui, "go 2002");

        expect(other != null);
        click(*ui, other);
        frame(*ui);

        scroll_the_list(*ui, -30 * 2000);
        expect(find_label(*ui, "row 3") != null);
        expect(ui.focus == null || ui.focus.label != "go 3"); // the click took the focus away from that row
    } @test

    scroll_to_shows_the_row_with_the_key :: () {
        r: Rows;
        ui: UI_State;

        start_rows(*ui, *r);

        defer free(*ui);
        defer array_free(r.ids);

        expect(scroll_to(r.list, 4000));
        frame(*ui);

        node := find_label(*ui, "row 4000");

        expect(node != null);
        expect(node.rect.y >= r.list.rect.y);
        expect(node.rect.y + node.rect.h <= r.list.rect.y + r.list.rect.h);

        // Back up: the row ends at the top edge.
        expect(scroll_to(r.list, 100));
        frame(*ui);
        expect_near(find_label(*ui, "row 100").rect.y, r.list.rect.y, 0.01);

        expect(!scroll_to(r.list, 999999));
    } @test

    // Rows of different heights: a row is as tall as the lines it holds.
    Tall :: struct {
        lines: [..] int;
        list: *Node;
        count: *Signal(int);
    }

    tall_build :: (t: *Tall) {
        t.count = signal(t.lines.count);

        for column() {
            t.list = virtual_list(t, (t: *Tall) -> int {
                return get(t.count);
            }, (t: *Tall, item: *Each_Item) {
                for 0..t.lines[peek(item.index)] - 1 label(tprint("row % line %", item.key, it));
            });
        }
    }

    // Where a row lies is only an estimate until the rows before it are measured.
    scroll_to_shows_a_row_far_past_the_measured_ones :: () {
        t: Tall;
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);
        defer array_free(t.lines);

        for 0..999 array_add(*t.lines, ifx it < 40 then 1 else 5);

        mount(*ui, *t, tall_build);
        frame(*ui);

        for target: u64.[50, 700, 999, 3] {
            expect(scroll_to(t.list, target));
            frame(*ui);
            row := find_label(*ui, tprint("row % line 0", target));

            require(row != null);
            expect(row.rect.y >= t.list.rect.y && row.rect.y + row.rect.h <= t.list.rect.y + t.list.rect.h);
        }
    } @test

    measured_rows_give_the_list_an_estimated_extent_that_settles :: () {
        t: Tall;
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);
        defer array_free(t.lines);

        for 0..999 array_add(*t.lines, 1 + it % 3);

        mount(*ui, *t, tall_build);
        frame(*ui);

        first := find_label(*ui, "row 0 line 0");

        expect(first != null);

        // The first row, one line, sets the estimate for all of them; the rows built are measured.
        line := first.rect.h;

        expect(t.list.content.y >= 1000 * line);
        expect(find_label(*ui, "row 999 line 0") == null);

        total := 0.0;
        for t.lines total += it * line;

        // The extent is an estimate that moves towards the truth as rows are measured.
        expect(t.list.content.y < total);

        // Walk the whole list a page at a time: once every row has been measured, the extent is exact
        // and the last row ends at the bottom of the list.
        while t.list.scroll_y + t.list.rect.h < t.list.content.y - 0.5 {
            scroll_the_list(*ui, 100);
        }

        scroll_the_list(*ui, 100);
        expect_near(t.list.content.y, total, 0.5);
        last := find_label(*ui, "row 999 line 0");

        expect(last != null);
        expect_near(last.rect.y + last.rect.h * t.lines[999], t.list.rect.y + t.list.rect.h, 0.5);
    } @test

    variable_rows_stack_without_gaps_or_overlap :: () {
        t: Tall;
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);
        defer array_free(t.lines);

        for 0..99 array_add(*t.lines, 1 + it % 4);

        mount(*ui, *t, tall_build);
        frame(*ui);

        scroll_the_list(*ui, 120);

        previous: *Node;

        for 0..99 {
            node := find_label(*ui, tprint("row % line 0", it));
            if !node continue;

            column := node.parent;
            if previous expect_near(column.rect.y, previous.rect.y + previous.rect.h, 0.01);

            previous = column;
        }

        expect(previous != null);
    } @test

    // The list is disposed with its scope: rows, nodes and the entry in the UI's lists.
    freeing_the_list_frees_every_row :: () {
        r: Rows;
        ui: UI_State;

        start_rows(*ui, *r);

        defer array_free(r.ids);

        scroll_the_list(*ui, 30 * 300);
        expect(ui.virtuals.count == 1);

        free(*ui);
        expect_equal(ui.virtuals.count, 0);
    } @test

    a_list_without_a_key_uses_the_index :: () {
        r: Rows;
        ui := headless(.{ width = 300, height = 220 });

        defer free(*ui);

        mount(*ui, *r, (r: *Rows) {
            for column() {
                r.list = virtual_list(r, (r: *Rows) -> int {
                    return 5000;
                }, (r: *Rows, item: *Each_Item) {
                    label(tprint("n%", item.key));
                }, .{ row_height = 20 });
            }
        });
        frame(*ui);

        expect(find_label(*ui, "n0") != null);
        expect(scroll_to(r.list, 3000));
        frame(*ui);
        expect(find_label(*ui, "n3000") != null);
    } @test

    // Setting up one row's text must reach only that row, however many rows exist.
    one_row_changing_touches_a_constant_number_of_nodes :: () {
        counts: [3] int;
        computed: [3] int;

        for size, i: int.[100, 10000, 100000] {
            r: Rows;
            ui: UI_State;

            start_rows(*ui, *r);

            set(r.count, size);
            frame(*ui);

            reset_stats(*ui);
            set(r.picked, 4);
            frame(*ui);

            counts[i] = ui.stats.nodes_measured + ui.stats.nodes_arranged + ui.stats.nodes_painted;
            expect(counts[i] <= 4);
            computed[i] = ui.stats.computations;

            free(*ui);
            array_free(r.ids);
        }

        expect_equal(counts[0], counts[1]);
        expect_equal(counts[1], counts[2]);

        // Every row in view re-reads the picked key; the rows out of view do not exist to be asked.
        expect_equal(computed[0], computed[1]);
        expect_equal(computed[1], computed[2]);
    } @test

    an_idle_virtual_list_does_no_work :: () {
        r: Rows;
        ui: UI_State;

        start_rows(*ui, *r);

        defer free(*ui);
        defer array_free(r.ids);

        reset_stats(*ui);
        expect(!frame(*ui));
        expect(!frame(*ui));
        expect(!needs_frame(*ui));

        expect_equal(ui.stats.computations, 0);
        expect_equal(ui.stats.nodes_created, 0);
        expect_equal(ui.stats.nodes_measured, 0);
        expect_equal(ui.stats.nodes_arranged, 0);
        expect_equal(ui.stats.nodes_painted, 0);
        expect_equal(ui.stats.frames_drawn, 0);
    } @test

    resizing_the_window_builds_the_rows_the_new_size_shows :: () {
        r: Rows;
        ui: UI_State;

        start_rows(*ui, *r);

        defer free(*ui);
        defer array_free(r.ids);

        expect(find_label(*ui, "row 30") == null);

        resize(*ui, 300, 800);
        frame(*ui);
        expect(find_label(*ui, "row 30") != null);
        expect(find_label(*ui, "row 45") == null);

        resize(*ui, 300, 220);
        frame(*ui);
        expect(find_label(*ui, "row 30") == null);
    } @test

    // The rows built are one under the other, none over another, and the last row is at the bottom of the view. A list
    // this long has offsets that 32-bit floats only tell apart to 8 points.
    expect_rows_stacked :: (ui: *UI_State, list: *Node, count: int) {
        expect(list.children.count > 3);

        for 1..list.children.count - 1 {
            above := list.children[it - 1].rect;

            expect_near(list.children[it].rect.y, above.y + above.h, 0.01);
        }

        last := find_label(ui, tprint("row %", count - 1));

        require(last != null);
        expect(last.rect.y >= 0 && last.rect.y < list.rect.h);
    }

    Long_List :: struct {
        count: int;
        list: *Node;
    }

    rows_of_a_list_with_millions_of_rows_do_not_overlap :: () {
        long: Long_List;
        long.count = 5_000_000;

        ui := headless(.{ width = 300, height = 110 });

        defer free(*ui);

        mount(*ui, *long, (l: *Long_List) {
            l.list = virtual_list(l, (l: *Long_List) -> int {
                return l.count;
            }, (l: *Long_List, item: *Each_Item) {
                label(tprint("row %", item.key));
            }, .{ row_height = 22 });
        });
        frame(*ui);
        scroll_to_index(long.list, long.count - 1);
        frame(*ui);

        expect_rows_stacked(*ui, long.list, long.count);
    } @test

    measured_rows_of_a_list_with_millions_of_rows_do_not_overlap :: () {
        long: Long_List;
        long.count = 2_000_000;

        ui := headless(.{ width = 300, height = 110 });

        defer free(*ui);

        mount(*ui, *long, (l: *Long_List) {
            l.list = virtual_list(l, (l: *Long_List) -> int {
                return l.count;
            }, (l: *Long_List, item: *Each_Item) {
                label(tprint("row %", item.key), .{ size = ifx item.key % 2 then 16.0 else 13.0 });
            });
        });
        frame(*ui);
        scroll_to_index(long.list, long.count - 1);
        frame(*ui);

        expect_rows_stacked(*ui, long.list, long.count);
    } @test
}
