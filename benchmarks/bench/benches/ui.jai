// Extensions/UI on a headless window: what a frame costs for lists of 100, 10 000 and 100 000 rows,
// as a plain `each` and as a `virtual_list`. Each bench is one frame (the first frame also builds the
// app), and the numbers to read are the instructions and the allocations per frame: they follow
// the work a frame does, where a time would follow the machine. The first line of the report is the
// runner's own and is not what these cases are for.
//
// Idle frames, a changed row, scrolling and resizing use one UI per process, built before the loop
// and left alone by it. Instruction counts need a CPU counter (Linux); where there is none the
// report says why.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    // A list of `rows` rows, each one line of text. Row 5 reads `watched`, so a bench can change one
    // row's text.
    Bench_List :: struct {
        rows: int;
        virtual: bool;
        watched: *Signal(string);
        list: *Node;
    }

    // A UI that is built once per process and kept: the app it shows must not move after `mount`.
    Fixture :: struct {
        ui: UI_State;
        app: Bench_List;
        ready: bool;
    }

    LIST_HEIGHT :: 600.0;
    ROW_HEIGHT :: 20.0;

    bench_rows :: (app: *Bench_List) -> int {
        return app.rows;
    }

    bench_row :: (app: *Bench_List, item: *Each_Item) {
        if item.key == 6 {
            label(app, (app: *Bench_List) -> string {
                return get(app.watched);
            });
        } else {
            label(tprint("row %", item.key));
        }
    }

    bench_build :: (app: *Bench_List) {
        app.watched = signal("row 6");

        for column() {
            if app.virtual {
                app.list = virtual_list(app, bench_rows, bench_row, .{ row_height = ROW_HEIGHT });
            } else {
                for scroll(.{ grow = 1 }) {
                    each(app, bench_rows, bench_row);
                }

            }
        }
    }

    start :: (fixture: *Fixture, rows: int, virtual: bool) {
        if fixture.ready return;

        fixture.ready = true;
        fixture.app.rows = rows;
        fixture.app.virtual = virtual;
        fixture.ui = headless(.{ width = 800, height = LIST_HEIGHT });
        mount(*fixture.ui, *fixture.app, bench_build);
        frame(*fixture.ui);

        if !virtual fixture.app.list = find_role(*fixture.ui, .SCROLL);
    }

    // The first frame: a new UI, the app built and one frame drawn.
    first_frame :: (b: *Bench, rows: int, virtual: bool) {
        count_instructions(b);

        for b {
            ui := headless(.{ width = 800, height = LIST_HEIGHT });
            app := Bench_List.{ rows = rows, virtual = virtual };

            mount(*ui, *app, bench_build);
            black_box(frame(*ui));
            free(*ui);
        }
    }

    // A frame with nothing to do.
    idle_frame :: (b: *Bench, fixture: *Fixture, rows: int, virtual: bool) {
        start(fixture, rows, virtual);
        count_instructions(b);

        for b {
            black_box(frame(*fixture.ui));
        }
    }

    // One row's text is replaced, then a frame.
    changed_row :: (b: *Bench, fixture: *Fixture, rows: int, virtual: bool) {
        start(fixture, rows, virtual);
        count_instructions(b);

        for b {
            set(fixture.app.watched, ifx it % 2 == 0 then "row 7" else "row 6");
            black_box(frame(*fixture.ui));
        }
    }

    // The list is moved one page down, then one page up, a frame each time, from the middle.
    scroll_page :: (b: *Bench, fixture: *Fixture, rows: int, virtual: bool) {
        start(fixture, rows, virtual);

        ui := *fixture.ui;
        middle := cast(int) (rows / 2);

        if virtual scroll_to_index(fixture.app.list, middle);
        else {
            send_mouse_move(ui, 20, 20);
            send_scroll(ui, 0, middle * 17.5);
        }

        frame(ui);
        send_mouse_move(ui, 20, 20);
        frame(ui);

        count_instructions(b);

        for b {
            send_scroll(ui, 0, ifx it % 2 == 0 then LIST_HEIGHT else -LIST_HEIGHT);
            black_box(frame(ui));
        }
    }

    // The window gets another size, then a frame.
    resized :: (b: *Bench, fixture: *Fixture, rows: int, virtual: bool) {
        start(fixture, rows, virtual);
        count_instructions(b);

        for b {
            if it % 2 == 0 resize(*fixture.ui, 900, 700);
            else resize(*fixture.ui, 800, LIST_HEIGHT);

            black_box(frame(*fixture.ui));
        }
    }

    first_frame_each_100 :: (b: *Bench) {
        first_frame(b, 100, false);
    } @bench @samples(10)
    first_frame_each_10k :: (b: *Bench) {
        first_frame(b, 10_000, false);
    } @bench @samples(10)
    first_frame_each_100k :: (b: *Bench) {
        first_frame(b, 100_000, false);
    } @bench @samples(10)
    first_frame_virtual_100 :: (b: *Bench) {
        first_frame(b, 100, true);
    } @bench @samples(10)
    first_frame_virtual_10k :: (b: *Bench) {
        first_frame(b, 10_000, true);
    } @bench @samples(10)
    first_frame_virtual_100k :: (b: *Bench) {
        first_frame(b, 100_000, true);
    } @bench @samples(10)

    each_100: Fixture;

    each_10k: Fixture;
    each_100k: Fixture;
    virtual_100: Fixture;
    virtual_10k: Fixture;
    virtual_100k: Fixture;

    idle_frame_each_100 :: (b: *Bench) {
        idle_frame(b, *each_100, 100, false);
    } @bench @samples(10)
    idle_frame_each_10k :: (b: *Bench) {
        idle_frame(b, *each_10k, 10_000, false);
    } @bench @samples(10)
    idle_frame_each_100k :: (b: *Bench) {
        idle_frame(b, *each_100k, 100_000, false);
    } @bench @samples(10)
    idle_frame_virtual_100 :: (b: *Bench) {
        idle_frame(b, *virtual_100, 100, true);
    } @bench @samples(10)
    idle_frame_virtual_10k :: (b: *Bench) {
        idle_frame(b, *virtual_10k, 10_000, true);
    } @bench @samples(10)
    idle_frame_virtual_100k :: (b: *Bench) {
        idle_frame(b, *virtual_100k, 100_000, true);
    } @bench @samples(10)

    changed_row_each_100 :: (b: *Bench) {
        changed_row(b, *each_100, 100, false);
    } @bench @samples(10)
    changed_row_each_10k :: (b: *Bench) {
        changed_row(b, *each_10k, 10_000, false);
    } @bench @samples(10)
    changed_row_each_100k :: (b: *Bench) {
        changed_row(b, *each_100k, 100_000, false);
    } @bench @samples(10)
    changed_row_virtual_100 :: (b: *Bench) {
        changed_row(b, *virtual_100, 100, true);
    } @bench @samples(10)
    changed_row_virtual_10k :: (b: *Bench) {
        changed_row(b, *virtual_10k, 10_000, true);
    } @bench @samples(10)
    changed_row_virtual_100k :: (b: *Bench) {
        changed_row(b, *virtual_100k, 100_000, true);
    } @bench @samples(10)

    scroll_page_each_100k :: (b: *Bench) {
        scroll_page(b, *each_100k, 100_000, false);
    } @bench @samples(10)
    scroll_page_virtual_100k :: (b: *Bench) {
        scroll_page(b, *virtual_100k, 100_000, true);
    } @bench @samples(10)

    resized_each_10k :: (b: *Bench) {
        resized(b, *each_10k, 10_000, false);
    } @bench @samples(10)
    resized_virtual_100k :: (b: *Bench) {
        resized(b, *virtual_100k, 100_000, true);
    } @bench @samples(10)

    // Typing into a text editor of 10 000 lines: a letter, then taking it back, a frame each.
    Typing :: struct {
        edit: Text_Edit;
        ui: UI_State;
        ready: bool;
    }

    typing: Typing;

    type_into_editor :: (b: *Bench) {
        if !typing.ready {
            typing.ready = true;

            builder: String_Builder;
            for 0..9999 print_to_builder(*builder, "line % of the file, some text to shape\n", it);

            set_contents(*typing.edit, builder_to_string(*builder));
            typing.ui = headless(.{ width = 800, height = LIST_HEIGHT });
            mount(*typing.ui, *typing.edit, (edit: *Text_Edit) {
                for column() text_editor(edit);
            });
            frame(*typing.ui);
            click(*typing.ui, find_role(*typing.ui, .TEXT_EDITOR));
            frame(*typing.ui);
        }

        count_instructions(b);

        for b {
            if it % 2 == 0 send_text(*typing.ui, "x");
            else send_key(*typing.ui, .BACKSPACE);

            black_box(frame(*typing.ui));
        }
    } @bench @samples(10)
}
