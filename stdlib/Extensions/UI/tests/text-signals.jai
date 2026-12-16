// A Text_Edit's caret and selection signals, and one edit shown by several editors.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Status_App :: struct {
        edit: Text_Edit;
        caret_runs: int;
        selection_runs: int;
        has_runs: int;
    }

    status_build :: (app: *Status_App) {
        for column(.{ grow = 1 }) {
            text_editor(*app.edit);
            label_with(app, (a: *Status_App) -> string {
                a.caret_runs += 1;
                return tprint("caret %", caret_of(*a.edit));
            });
            label_with(app, (a: *Status_App) -> string {
                a.selection_runs += 1;
                start, end := selection_of(*a.edit);
                return tprint("selected %-%", start, end);
            });
            label_with(app, (a: *Status_App) -> string {
                a.has_runs += 1;
                return ifx has_selection_of(*a.edit) then "has selection" else "no selection";
            });
        }
    }

    widgets_react_to_the_caret_and_the_selection :: () {
        app: Status_App;
        ui := headless(.{ width = 400, height = 300 });

        defer {
            free(*ui);
            free(*app.edit);
        }

        mount(*ui, *app, status_build);
        frame(*ui);
        click(*ui, find_role(*ui, .TEXT_EDITOR));
        frame(*ui);
        send_text(*ui, "abc");
        frame(*ui);

        expect(find(*ui, .{ text = "caret 3" }) != null);
        expect(find(*ui, .{ text = "no selection" }) != null);

        // Moving the caret changes the caret and where an empty selection sits, not whether there is one.
        had := app.has_runs;

        send_key(*ui, .ARROW_LEFT);
        frame(*ui);
        expect(find(*ui, .{ text = "caret 2" }) != null);
        expect(find(*ui, .{ text = "selected 2-2" }) != null);
        expect_equal(app.has_runs, had);

        send_key(*ui, .ARROW_LEFT, .{ shift = true });
        frame(*ui);
        expect(find(*ui, .{ text = "caret 1" }) != null);
        expect(find(*ui, .{ text = "selected 1-2" }) != null);
        expect(find(*ui, .{ text = "has selection" }) != null);

        // Extending a selection that already exists changes where it ends, not whether it is there.
        had = app.has_runs;
        send_key(*ui, .ARROW_LEFT, .{ shift = true });
        frame(*ui);
        expect(find(*ui, .{ text = "selected 0-2" }) != null);
        expect_equal(app.has_runs, had);
    } @test

    a_change_that_moves_nothing_does_not_wake_the_readers :: () {
        app: Status_App;
        ui := headless(.{ width = 400, height = 300 });

        defer {
            free(*ui);
            free(*app.edit);
        }

        mount(*ui, *app, status_build);
        frame(*ui);
        click(*ui, find_role(*ui, .TEXT_EDITOR));
        frame(*ui);

        caret_before := app.caret_runs;
        selection_before := app.selection_runs;

        send_key(*ui, .ARROW_LEFT); // at the start of an empty text: nothing moves
        frame(*ui);

        expect_equal(app.caret_runs, caret_before);
        expect_equal(app.selection_runs, selection_before);
    } @test

    Shared_App :: struct {
        edit: Text_Edit;
    }

    one_text_edit_serves_two_editors :: () {
        app: Shared_App;
        ui := headless(.{ width = 400, height = 300 });

        defer {
            free(*ui);
            free(*app.edit);
        }

        mount(*ui, *app, (a: *Shared_App) {
            for column(.{ grow = 1 }) {
                text_editor(*a.edit);
                text_editor(*a.edit);
            }
        });
        frame(*ui);
        click(*ui, find_role(*ui, .TEXT_EDITOR));
        frame(*ui);

        reset_stats(*ui);
        send_text(*ui, "shared");
        frame(*ui);

        expect_equal(contents(*app.edit), "shared");
        expect_equal(ui.stats.nodes_painted, 2); // both editors show the new text
    } @test

    an_edit_outlives_the_ui_that_read_its_signals :: () {
        app: Status_App;

        defer free(*app.edit);

        {
            ui := headless(.{ width = 400, height = 300 });
            defer free(*ui);

            mount(*ui, *app, status_build);
            frame(*ui);
        }

        // The UI is gone; changing the text must not reach into it.
        insert_text(*app.edit, "text");
        move_caret(*app.edit, 1);
        expect_equal(contents(*app.edit), "text");

        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, status_build);
        frame(*ui);
        expect(find(*ui, .{ text = "caret 1" }) != null);
    } @test
}
