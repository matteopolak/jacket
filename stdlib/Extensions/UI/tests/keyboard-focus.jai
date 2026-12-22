// Ours: Tab and Shift+Tab move the keyboard focus through the widgets, and stay with a widget that types a tab.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Focus_App :: struct {
        name: Text_Edit;
    }

    build_focus_app :: (app: *Focus_App) {
        for column(.{ gap = 4, padding = 8 }) {
            button("Add", .{});
            button("Off", .{ enabled = false });
            text_field(*app.name, .{ placeholder = "Name" });
            button("Next", .{});

            for scroll(.{ height = 40 }) {
                for 0..9 button(tprint("Row %", it), .{});
            }
        }
    }

    tab_moves_the_focus :: () {
        app: Focus_App;
        app.name.single_line = true;
        ui := headless(.{ width = 300, height = 300 });

        defer free(*app.name);
        defer free(*ui);

        mount(*ui, *app, build_focus_app);
        frame(*ui);

        tab :: (ui: *UI_State, shift := false) -> *Node {
            send_key(ui, .TAB, .{ shift = shift });
            frame(ui);
            return ui.focus;
        }

        expect_equal(tab(*ui).label, "Add");
        expect(interaction_of(ui.focus).focus_visible);
        // The disabled button is passed over; a one-line field has no use for Tab.
        expect(tab(*ui).role == .TEXT_FIELD);
        expect_equal(tab(*ui).label, "Next");
        expect(tab(*ui, shift = true).role == .TEXT_FIELD);
        expect_equal(tab(*ui, shift = true).label, "Add");
        // Backwards from the first goes to the last.
        expect_equal(tab(*ui, shift = true).label, "Row 9");
        // and a widget scrolled out of view is brought into it.
        row := ui.focus;

        frame(*ui);
        expect(row.clip.h >= row.rect.h && row.rect.h > 0);
    } @test

    tab_stays_in_a_text_editor :: () {
        edit: Text_Edit;
        ui := headless(.{ width = 300, height = 200 });

        defer free(*edit);
        defer free(*ui);

        mount(*ui, *edit, (edit: *Text_Edit) {
            for column() {
                button("Before", .{});
                text_editor(edit);
            }
        });
        frame(*ui);
        click(*ui, find_role(*ui, .TEXT_EDITOR));
        frame(*ui);
        send_key(*ui, .TAB);
        frame(*ui);

        expect(ui.focus == find_role(*ui, .TEXT_EDITOR));
        expect(contents(*edit).count > 0);
    } @test
}
