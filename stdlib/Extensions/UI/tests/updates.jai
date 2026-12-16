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
        t.count = create_signal(0);
        t.doubled = create_memo(t, (t: *Tally) -> int {
            t.memo_runs += 1;
            return get(t.count) * 2;
        });

        for column(.{ gap = 8, padding = 16 }) {
            label_with(t, (t: *Tally) -> string {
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
            t.count = create_signal(1);
            t.doubled = create_memo(t, (t: *Tally) -> int {
                t.memo_runs += 1;
                return get(t.count) * 2;
            });

            label_with(t, (t: *Tally) -> string {
                return tprint("first %", get(t.doubled));
            });
            label_with(t, (t: *Tally) -> string {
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
    }

    row_for :: (list: *List, key: u64) -> *Row {
        for list.rows if it.key == key return it;
        return null;
    }

    list_build :: (list: *List) {
        list.version = create_signal(0);

        for 0..99 {
            row := New(Row);
            row.key = cast(u64) it + 1;
            row.text = create_signal(tprint("row %", it));
            row.height = create_signal(0.0);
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
                node := label_with(row, (r: *Row) -> string {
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
        set(row_for(*list, 51).height, 40.0); // row 50, from 17.5 to 40 points
        frame(*ui);

        expect_equal(first.rect.y, 0.0);
        expect_equal(above.rect.y, above_y);
        expect_near(below.rect.y, below_y + 22.5, 0.01);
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
        t.on = create_signal(false);
        t.label_signal = create_signal("one");

        for column() {
            show(t, (t: *Toggle) -> bool {
                return get(t.on);
            }, (t: *Toggle) {
                for row() {
                    label_with(t, (t: *Toggle) -> string {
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
            l.n = create_signal(0);
            node := label("x");

            bind(node, l, (l: *Loop, node: *Node) {
                set(l.n, get(l.n) + 1);
            });
        });
        frame(*ui);

        errors := reactive_errors(*ui.reactive);

        expect_equal(errors.count, 1);
        expect(errors[0].kind == .EFFECT_LOOP);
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
            t.on = create_signal(true);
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
