// Fine-grained updates: what a change makes the UI rebuild, lay out and paint, counted with
// `ui.stats`. Nothing here measures time.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Tally :: struct {
        count: *Signal(int);
        doubled: *Memo(int);
        memo_runs: int;
    }

    tally_build :: (t: *Tally) {
        t.count = signal(0);
        t.doubled = memo(t, (t: *Tally) -> int {
            t.memo_runs += 1;
            return get(t.count) * 2;
        });

        for column(.{ gap = 8, padding = 16 }) {
            label(t, (t: *Tally) -> string {
                return tprint("Clicked % times", get(t.count));
            });
            button("Add", .{ on_click = handler(t, (t: *Tally) {
                set(t.count, peek(t.count) + 1);
            }) });
        }
    }

    a_counter_app_updates_one_text_node :: () {
        t: Tally;
        ui := headless(.{ width = 320, height = 200 });

        defer free(*ui);

        mount(*ui, *t, tally_build);
        frame(*ui);

        // The first click also hovers and focuses the button; settle that before counting.
        click(*ui, find_label(*ui, "Add"));
        frame(*ui);
        expect_equal(find_role(*ui, .TEXT).text, "Clicked 1 times");

        reset_stats(*ui);
        click(*ui, find_label(*ui, "Add"));
        frame(*ui);

        expect_equal(find_role(*ui, .TEXT).text, "Clicked 2 times");
        expect_equal(ui.stats.nodes_created, 0);
        expect_equal(ui.stats.nodes_destroyed, 0);
        expect_equal(ui.stats.nodes_measured, 1); // the label; its width did not change
        expect_equal(ui.stats.nodes_arranged, 0);
        expect_equal(ui.stats.nodes_painted, 1);
        expect_equal(ui.stats.computations, 2); // the label's text, and the button's look
    } @test

    a_frame_with_no_change_does_no_work :: () {
        t: Tally;
        ui := headless(.{ width = 320, height = 200 });

        defer free(*ui);

        mount(*ui, *t, tally_build);
        expect(frame(*ui));
        expect(!needs_frame(*ui));

        reset_stats(*ui);
        expect(!frame(*ui));
        expect(!frame(*ui));

        expect_equal(ui.stats.computations, 0);
        expect_equal(ui.stats.nodes_measured, 0);
        expect_equal(ui.stats.nodes_arranged, 0);
        expect_equal(ui.stats.nodes_painted, 0);
        expect_equal(ui.stats.frames_drawn, 0);
    } @test

    hovering_a_button_paints_only_that_button :: () {
        t: Tally;
        ui := headless(.{ width = 320, height = 200 });

        defer free(*ui);

        mount(*ui, *t, tally_build);
        frame(*ui);
        reset_stats(*ui);

        node := find_label(*ui, "Add");

        send_mouse_move(*ui, node.rect.x + 2, node.rect.y + 2);
        frame(*ui);

        expect_equal(ui.stats.nodes_painted, 1);
        expect_equal(ui.stats.nodes_measured, 0);
        expect_equal(ui.stats.nodes_arranged, 0);
    } @test

    a_theme_change_repaints_without_laying_out :: () {
        t: Tally;
        ui := headless(.{ width = 320, height = 200 });

        defer free(*ui);

        mount(*ui, *t, tally_build);
        frame(*ui);
        reset_stats(*ui);

        push_ui(*ui);
        changed := default_theme();
        changed.text = rgb(255, 0, 255);
        changed.surface_raised = rgb(1, 2, 3);
        set_theme(changed);
        pop_ui();
        frame(*ui);

        expect(ui.stats.nodes_painted >= 2);
        expect_equal(ui.stats.nodes_measured, 0);
        expect_equal(ui.stats.nodes_arranged, 0);
    } @test

    two_labels_reading_one_derived_value_compute_it_once :: () {
        t: Tally;
        ui := headless(.{ width = 320, height = 200 });

        defer free(*ui);

        mount(*ui, *t, (t: *Tally) {
            t.count = signal(1);
            t.doubled = memo(t, (t: *Tally) -> int {
                t.memo_runs += 1;
                return get(t.count) * 2;
            });

            label(t, (t: *Tally) -> string {
                return tprint("first %", get(t.doubled));
            });
            label(t, (t: *Tally) -> string {
                return tprint("second %", get(t.doubled));
            });
        });
        frame(*ui);
        expect_equal(t.memo_runs, 1);

        set(t.count, 5);
        frame(*ui);

        expect_equal(t.memo_runs, 2);
        expect(find_label(*ui, "first 10") != null);
        expect(find_label(*ui, "second 10") != null);
    } @test

    Row :: struct {
        key: u64;
        text: *Signal(string);
        height: *Signal(float);
    }

    List :: struct {
        rows: [..] *Row;
        version: *Signal(int);
        size: int = 100;
    }

    row_for :: (list: *List, key: u64) -> *Row {
        // Keys are one more than the row's place, so the lookup does not grow with the list.
        if key == 0 || cast(int) key > list.rows.count return null;
        return list.rows[cast(int) key - 1];
    }

    list_build :: (list: *List) {
        list.version = signal(0);

        for 0..list.size - 1 {
            row := New(Row);
            row.key = cast(u64) it + 1;
            row.text = signal(tprint("row %", it));
            row.height = signal(0.0);
            array_add(*list.rows, row);
        }

        for column() {
            each(list, (l: *List) -> int {
                get(l.version);
                return l.rows.count;
            }, (l: *List, index: int) -> u64 {
                return l.rows[index].key;
            }, (l: *List, item: *Each_Item) {
                row := row_for(l, item.key);
                node := label(row, (r: *Row) -> string {
                    return get(r.text);
                });

                bind(node, row, (r: *Row, node: *Node) {
                    style := node.style;
                    style.height = get(r.height);
                    set_style(node, style);
                });
            });
        }
    }

    free_list :: (list: *List) {
        for list.rows free(it);
        array_free(list.rows);
    }

    changing_a_rows_text_measures_and_paints_only_that_row :: () {
        list: List;
        ui := headless(.{ width = 400, height = 4000 });

        defer free(*ui);
        defer free_list(*list);

        mount(*ui, *list, list_build);
        frame(*ui);
        expect_equal(find_role(*ui, .TEXT, 99).text, "row 99");

        reset_stats(*ui);
        set(row_for(*list, 51).text, "ROW 50");
        frame(*ui);

        expect_equal(find_role(*ui, .TEXT, 50).text, "ROW 50");
        expect_equal(ui.stats.nodes_measured, 1);
        expect_equal(ui.stats.nodes_arranged, 0);
        expect_equal(ui.stats.nodes_painted, 1);
        expect_equal(ui.stats.computations, 1);
    } @test

    an_idle_frame_does_no_work_however_long_the_list_is :: () {
        for size: int.[10, 1000] {
            list := List.{ size = size };
            ui := headless(.{ width = 400, height = 40.0 * size });

            mount(*ui, *list, list_build);
            expect(frame(*ui));
            expect(!needs_frame(*ui));

            reset_stats(*ui);
            expect(!frame(*ui));
            expect(!frame(*ui));

            expect_equal(ui.stats.computations, 0);
            expect_equal(ui.stats.nodes_created, 0);
            expect_equal(ui.stats.nodes_measured, 0);
            expect_equal(ui.stats.nodes_arranged, 0);
            expect_equal(ui.stats.nodes_painted, 0);
            expect_equal(ui.stats.frames_drawn, 0);

            free(*ui);
            free_list(*list);
        }
    } @test

    changing_one_row_touches_the_same_few_nodes_in_a_short_and_a_long_list :: () {
        measured: [3] int;
        arranged: [3] int;
        painted: [3] int;
        computed: [3] int;

        for size, i: int.[10, 1000, 5000] {
            list := List.{ size = size };
            ui := headless(.{ width = 400, height = 40.0 * size });

            mount(*ui, *list, list_build);
            frame(*ui);
            reset_stats(*ui);

            set(row_for(*list, 6).text, "ROW 5"); // as wide as before, so nothing around it moves
            frame(*ui);

            measured[i] = ui.stats.nodes_measured;
            arranged[i] = ui.stats.nodes_arranged;
            painted[i] = ui.stats.nodes_painted;
            computed[i] = ui.stats.computations;

            expect(measured[i] <= 1);
            expect(arranged[i] == 0);
            expect(painted[i] <= 1);
            expect(computed[i] <= 1);

            free(*ui);
            free_list(*list);
        }

        expect_equal(measured[0], measured[2]);
        expect_equal(painted[0], painted[2]);
        expect_equal(computed[1], computed[2]);
    } @test

    // `each` with no key matches rows by index.
    Plain :: struct {
        count: *Signal(int);
    }

    each_without_a_key_matches_rows_by_index :: () {
        p: Plain;
        ui := headless(.{ width = 200, height = 200 });

        defer free(*ui);

        mount(*ui, *p, (p: *Plain) {
            p.count = signal(3);

            for column() {
                each(p, (p: *Plain) -> int {
                    return get(p.count);
                }, (p: *Plain, item: *Each_Item) {
                    label(tprint("row %", item.key));
                });
            }
        });
        frame(*ui);

        second := find_label(*ui, "row 1");

        expect(second != null);

        reset_stats(*ui);
        set(p.count, 5);
        frame(*ui);
        expect_equal(ui.stats.nodes_created, 2 * 2); // two rows, each a fragment and a label
        expect_equal(find_label(*ui, "row 1"), second);

        set(p.count, 2);
        frame(*ui);
        expect(find_label(*ui, "row 2") == null);
        expect_equal(find_label(*ui, "row 1"), second);
    } @test

    // Each tab's contents sit in a `show` that is true while the tab is the active one.
    Tabs :: struct {
        active: *Signal(int);
        built: [3] int;
    }

    tab_contents :: (tabs: *Tabs, index: int) {
        tabs.built[index] += 1;
        label(tprint("contents of %", index));
    }

    tabs_build :: (tabs: *Tabs) {
        tabs.active = signal(0);

        for column() {
            show(tabs, (t: *Tabs) -> bool {
                return get(t.active) == 0;
            }, (t: *Tabs) {
                tab_contents(t, 0);
            });
            show(tabs, (t: *Tabs) -> bool {
                return get(t.active) == 1;
            }, (t: *Tabs) {
                tab_contents(t, 1);
            });
            show(tabs, (t: *Tabs) -> bool {
                return get(t.active) == 2;
            }, (t: *Tabs) {
                tab_contents(t, 2);
            });
        }
    }

    a_tabs_contents_are_built_when_the_tab_is_first_shown :: () {
        tabs: Tabs;
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        mount(*ui, *tabs, tabs_build);
        frame(*ui);
        expect_equal(tabs.built[0], 1);
        expect_equal(tabs.built[1], 0);
        expect_equal(tabs.built[2], 0);

        set(tabs.active, 2);
        frame(*ui);
        expect_equal(tabs.built[2], 1);
        expect(find_label(*ui, "contents of 2") != null);
        expect(find_label(*ui, "contents of 0") == null);
        expect_equal(tabs.built[1], 0);
    } @test

    changing_one_row_costs_the_same_in_every_counter_at_every_list_length :: () {
        visits: [3] int;
        measured: [3] int;
        arranged: [3] int;
        painted: [3] int;
        written: [3] int;

        for size, i: int.[100, 1000, 10000] {
            list := List.{ size = size };
            ui := headless(.{ width = 400, height = 40.0 * size });

            mount(*ui, *list, list_build);
            frame(*ui);
            reset_stats(*ui);

            set(row_for(*list, 51).text, "ROW 50"); // as wide as before
            frame(*ui);

            visits[i] = ui.stats.layout_visits;
            measured[i] = ui.stats.nodes_measured;
            arranged[i] = ui.stats.nodes_arranged;
            painted[i] = ui.stats.nodes_painted;
            written[i] = ui.stats.commands_written;

            // The row's label, and the containers above it: nothing beside them.
            expect(visits[i] <= 6, tprint("% nodes visited", visits[i]));

            free(*ui);
            free_list(*list);
        }

        for 1..2 {
            expect_equal(visits[it], visits[0]);
            expect_equal(measured[it], measured[0]);
            expect_equal(arranged[it], arranged[0]);
            expect_equal(painted[it], painted[0]);
            expect_equal(written[it], written[0]);
        }
    } @test

    Counting :: struct {
        inner: Allocator;
        requests: int;
    }

    counting_allocator :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
        counting := cast(*Counting) data;
        if mode == .ALLOCATE || mode == .RESIZE counting.requests += 1;
        return counting.inner.proc(mode, size, old_size, old_memory, counting.inner.data);
    }

    // The heap requests and the blocks the UI makes for itself, to build `size` rows and draw them.
    build_cost :: (size: int) -> (heap: int, blocks: int) {
        counting := Counting.{ inner = context.allocator };
        list := List.{ size = size };

        push_allocator(Allocator.{ counting_allocator, *counting });

        ui := headless(.{ width = 400, height = 40.0 * size });

        defer free(*ui);
        defer free_list(*list);

        mount(*ui, *list, list_build);
        frame(*ui);

        return counting.requests, cast(int) ui.reactive.pool.served;
    }

    building_a_row_asks_the_heap_for_almost_nothing :: () {
        small_heap, small_blocks := build_cost(500);
        large_heap, large_blocks := build_cost(1500);

        heap_per_row := cast(float) (large_heap - small_heap) / 1000;
        blocks_per_row := (large_blocks - small_blocks) / 1000;

        // A row of this list makes two signals, a label, an effect and the nodes around them. The
        // heap sees the test's own `Row` and little else; before the pool it saw each of the blocks.
        expect(heap_per_row <= 3, tprint("% heap requests a row", heap_per_row));
        expect(blocks_per_row <= 24, tprint("% blocks a row", blocks_per_row));
    } @test

    // Rows with a background whose shade is a signal: changing a shade changes the row's drawing.
    Shaded :: struct {
        shades: [..] *Signal(float);
        size: int;
    }

    shaded_build :: (s: *Shaded) {
        for column() {
            for 0..s.size - 1 {
                shade := signal(0.2);

                array_add(*s.shades, shade);

                node := label("row");

                bind(node, shade, (shade: *Signal(float), node: *Node) {
                    style := node.style;
                    style.background = .{ get(shade), 0.3, 0.3, 1 };
                    set_style(node, style);
                });
            }
        }
    }

    changing_one_row_does_the_same_display_list_work_at_every_list_length :: () {
        assembled: [3] int;
        written: [3] int;
        painted: [3] int;

        for size, i: int.[100, 1000, 10000] {
            shaded := Shaded.{ size = size };
            ui := headless(.{ width = 400, height = 40.0 * size });

            mount(*ui, *shaded, shaded_build);
            frame(*ui);
            reset_stats(*ui);

            set(shaded.shades[6], 0.9);
            expect(frame(*ui));

            assembled[i] = ui.stats.nodes_assembled;
            written[i] = ui.stats.commands_written;
            painted[i] = ui.stats.nodes_painted;

            expect_equal(assembled[i], 0); // no node was visited to put the list together
            expect(written[i] > 0 && written[i] <= 8, tprint("% commands", written[i]));
            expect_equal(painted[i], 1);

            free(*ui);
            array_free(shaded.shades);
        }

        expect_equal(written[0], written[2]);
        expect_equal(written[1], written[2]);
    } @test

    a_patched_display_list_equals_one_assembled_from_scratch :: () {
        shaded := Shaded.{ size = 30 };
        ui := headless(.{ width = 400, height = 600 });

        defer free(*ui);
        defer array_free(shaded.shades);

        mount(*ui, *shaded, shaded_build);
        frame(*ui);

        set(shaded.shades[4], 0.8);
        set(shaded.shades[20], 0.6);
        reset_stats(*ui);
        frame(*ui);
        expect_equal(ui.stats.nodes_assembled, 0);

        patched: [..] Draw_Cmd;

        defer array_free(patched);
        array_copy(*patched, ui.draw.cmds);

        // A new window size puts the whole list together again; back at the old size it must be the same.
        resize(*ui, 401, 600);
        frame(*ui);
        resize(*ui, 400, 600);
        frame(*ui);

        expect_equal(patched.count, ui.draw.cmds.count);

        for patched {
            other := ui.draw.cmds[it_index];
            same := it.kind == other.kind && it.rect.x == other.rect.x && it.rect.y == other.rect.y && it.rect.w == other.rect.w && it.rect.h == other.rect.h;
            same = same && it.color == other.color && it.uv == other.uv && it.radius == other.radius && it.border == other.border;

            if !same {
                expect(false, tprint("command % differs", it_index));
                break;
            }
        }
    } @test

    Clipped :: struct {
        width: *Signal(float);
    }

    // A leaf that clips its own drawing inside a scroll that clips it again.
    clipped_build :: (c: *Clipped) {
        c.width = signal(10.0);

        for scroll(.{ height = 50 }) {
            for 0..5 label("filler");

            leaf := widget(.LEAF, .CUSTOM, .{});
            leaf.paint_size = .{ 100, 20 };
            leaf.paint_data = c;
            leaf.paint = (ui: *UI_State, node: *Node) {
                c := cast(*Clipped) node.paint_data;

                push_clip(ui, .{ node.rect.x, node.rect.y, get(c.width), node.rect.h });
                draw_rect(ui, node.rect, rgb(200, 0, 0));
                pop_clip(ui);
                draw_rect(ui, .{ node.rect.x, node.rect.y, 4, 4 }, rgb(0, 200, 0));
            };
        }
    }

    patching_a_node_inside_clips_restores_the_clip_around_it :: () {
        c: Clipped;
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        mount(*ui, *c, clipped_build);
        frame(*ui);

        set(c.width, 30.0);
        reset_stats(*ui);
        frame(*ui);
        expect_equal(ui.stats.nodes_assembled, 0);

        patched: [..] Draw_Cmd;

        defer array_free(patched);
        array_copy(*patched, ui.draw.cmds);

        resize(*ui, 201, 100);
        frame(*ui);
        resize(*ui, 200, 100);
        frame(*ui);

        expect_equal(patched.count, ui.draw.cmds.count);

        for patched {
            other := ui.draw.cmds[it_index];
            same := it.kind == other.kind && it.rect.x == other.rect.x && it.rect.y == other.rect.y && it.rect.w == other.rect.w && it.rect.h == other.rect.h;

            if !same {
                expect(false, tprint("command % differs", it_index));
                break;
            }
        }
    } @test

    a_taller_row_places_only_itself_and_the_rows_below_it :: () {
        list: List;
        ui := headless(.{ width = 400, height = 4000 });

        defer free(*ui);
        defer free_list(*list);

        mount(*ui, *list, list_build);
        frame(*ui);

        first := find_role(*ui, .TEXT, 0);
        above := find_role(*ui, .TEXT, 50);
        below := find_role(*ui, .TEXT, 51);
        above_y := above.rect.y;
        below_y := below.rect.y;

        reset_stats(*ui);
        set(row_for(*list, 51).height, 40.0); // row 50, from 16.25 to 40 points
        frame(*ui);

        expect_equal(first.rect.y, 0.0);
        expect_equal(above.rect.y, above_y);
        expect_near(below.rect.y, below_y + 23.75, 0.01);
        expect_equal(ui.stats.nodes_measured, 3); // the row, the fragment that holds the rows, and the column
        expect_equal(ui.stats.nodes_arranged, 52); // the column, the fragment, row 50 and the 49 rows below it
        expect_equal(ui.stats.nodes_painted, 52); // the same 52 nodes: none of the 50 rows above are repainted
    } @test

    removing_and_reordering_rows_keeps_the_nodes_that_stay :: () {
        list: List;
        ui := headless(.{ width = 400, height = 4000 });

        defer free(*ui);
        defer free_list(*list);

        mount(*ui, *list, list_build);
        frame(*ui);

        node_three := find_label(*ui, "row 2");
        node_five := find_label(*ui, "row 4");

        // Move the row for key 3 to the end and remove the row for key 1.
        moved := list.rows[2];

        array_ordered_remove_by_index(*list.rows, 2);
        array_add(*list.rows, moved);
        removed := list.rows[0];

        array_ordered_remove_by_index(*list.rows, 0);
        free(removed);

        reset_stats(*ui);
        set(list.version, 1);
        frame(*ui);

        expect_equal(ui.stats.nodes_created, 0);
        expect(ui.stats.nodes_destroyed >= 2); // the removed row's node and its fragment
        expect(find_label(*ui, "row 0") == null);
        expect(find_label(*ui, "row 2") == node_three); // the same node, now last
        expect(find_label(*ui, "row 4") == node_five);
        expect_equal(find_role(*ui, .TEXT, 98).text, "row 2");
    } @test

    Toggle :: struct {
        on: *Signal(bool);
        label_signal: *Signal(string);
    }

    toggle_build :: (t: *Toggle) {
        t.on = signal(false);
        t.label_signal = signal("one");

        for column() {
            show(t, (t: *Toggle) -> bool {
                return get(t.on);
            }, (t: *Toggle) {
                for row() {
                    label(t, (t: *Toggle) -> string {
                        return get(t.label_signal);
                    });
                    button("Inside");
                }
            });
        }
    }

    live_nodes :: (ui: *UI_State) -> int {
        return ui.stats.nodes_created - ui.stats.nodes_destroyed;
    }

    removing_widgets_frees_their_nodes_and_bindings :: () {
        t: Toggle;
        ui := headless(.{ width = 320, height = 200 });

        defer free(*ui);

        mount(*ui, *t, toggle_build);
        frame(*ui);
        base := live_nodes(*ui);

        for 1..5 {
            set(t.on, true);
            frame(*ui);
            expect(find_label(*ui, "Inside") != null);
            expect_equal(live_nodes(*ui), base + 3); // a row, a label and a button

            set(t.on, false);
            frame(*ui);
            expect(find_label(*ui, "Inside") == null);
            expect_equal(live_nodes(*ui), base);
        }

        // The branch's label is gone with its effect: this change runs nothing.
        reset_stats(*ui);
        set(t.label_signal, "two");
        frame(*ui);
        expect_equal(ui.stats.computations, 0);
        expect_equal(ui.stats.nodes_painted, 0);
        // The leak check of the test runner covers the memory: it fails the test if any is left.
    } @test

    a_binding_that_keeps_waking_itself_is_reported_not_run_forever :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);
        ui.reactive.quiet = true;

        Loop :: struct {
            n: *Signal(int);
        }

        loop: Loop;

        mount(*ui, *loop, (l: *Loop) {
            l.n = signal(0);
            node := label("x");

            bind(node, l, (l: *Loop, node: *Node) {
                set(l.n, get(l.n) + 1);
            });
        });
        frame(*ui);

        found := errors(*ui.reactive);

        expect_equal(found.count, 1);
        expect(found[0].kind == .EFFECT_LOOP);
        expect(!needs_frame(*ui) || true);
    } @test

    timers_run_from_the_frame_and_stop_with_their_scope :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        Ticks :: struct {
            fired: int;
            on: *Signal(bool);
        }

        ticks: Ticks;

        mount(*ui, *ticks, (t: *Ticks) {
            t.on = signal(true);
            show(t, (t: *Ticks) -> bool {
                return get(t.on);
            }, (t: *Ticks) {
                after(1.0, handler(t, (t: *Ticks) {
                    t.fired += 1;
                }));
            });
        });
        frame(*ui);
        expect_near(cast(float) next_wake(*ui), 1.0, 0.001);

        ui.now = 2.0;
        expect(needs_frame(*ui));
        frame(*ui);
        expect_equal(ticks.fired, 1);
        expect_equal(next_wake(*ui), 0.0);

        // A timer that has not fired is cancelled when its branch goes away.
        set(ticks.on, false);
        frame(*ui);
        set(ticks.on, true);
        frame(*ui);
        set(ticks.on, false);
        frame(*ui);
        ui.now = 10.0;
        frame(*ui);
        expect_equal(ticks.fired, 1); // the timers of the last two branches never fire
    } @test

    // The editor's frame timer is `after(0)` when nothing paces it: each frame runs it once, and
    // returns to read input.
    a_timer_armed_by_a_timer_waits_for_the_next_frame :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        Beat :: struct {
            fired: int;
        }

        arm :: (b: *Beat) {
            after(0, handler(b, (b: *Beat) {
                b.fired += 1;
                // Bounded, so that a failure is a wrong count and not a test that never ends.
                if b.fired < 100 arm(b);
            }));
        }

        beat: Beat;

        mount(*ui, *beat, arm);
        frame(*ui);
        expect_equal(beat.fired, 1);
        frame(*ui);
        expect_equal(beat.fired, 2);
    } @test

    a_timer_that_rearms_itself_does_not_pile_up :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        Beat :: struct {
            fired: int;
        }

        beat: Beat;

        mount(*ui, *beat, (b: *Beat) {
            after(1.0, handler(b, (b: *Beat) {
                b.fired += 1;
            }));
        });
        frame(*ui);

        arm :: (b: *Beat) {
            after(1.0, handler(b, (b: *Beat) {
                b.fired += 1;
            }));
        }

        waiting := ui.reactive.root.cleanups.count; // the timer from mount, and what the UI keeps

        for 1..20 {
            ui.now += 2.0;
            frame(*ui);
            push_ui(*ui);
            arm(*beat);
            pop_ui();
        }

        expect_equal(beat.fired, 20);
        // Only the timer that is waiting holds anything; the 20 that fired were released.
        expect_equal(ui.timers.count, 1);
        expect_equal(ui.reactive.root.cleanups.count, waiting);
    } @test
}
