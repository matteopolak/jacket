// One Text_Edit shown by a text_editor and a text_field: each widget keeps its own Enter.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Both :: struct {
        edit: Text_Edit;
        submitted: int;
    }

    both_build :: (b: *Both) {
        for column(.{ grow = 1 }) {
            text_editor(*b.edit);
            text_field(*b.edit, .{ on_submit = handler(b, (b: *Both) {
                b.submitted += 1;
            }) });
        }
    }

    a_field_and_an_editor_over_one_edit_keep_their_own_enter :: () {
        b: Both;
        ui := headless(.{ width = 400, height = 300 });

        defer {
            free(*ui);
            free(*b.edit);
        }

        mount(*ui, *b, both_build);
        frame(*ui);

        click(*ui, find_role(*ui, .TEXT_EDITOR));
        frame(*ui);
        send_text(*ui, "a");
        send_key(*ui, .ENTER);
        send_text(*ui, "b");
        frame(*ui);
        expect_equal(contents(*b.edit), "a\nb"); // the editor takes the line break
        expect_equal(b.submitted, 0);

        click(*ui, find_role(*ui, .TEXT_FIELD));
        frame(*ui);
        send_key(*ui, .ENTER);
        frame(*ui);
        expect_equal(b.submitted, 1); // the field submits
        expect_equal(contents(*b.edit), "a\nb");

        // Text committed in the field has its line breaks replaced; the editor keeps them.
        send_composition(*ui, "x\ny", commit = true);
        frame(*ui);
        expect_equal(contents(*b.edit), "ax y\nb"); // the break became a space

        click(*ui, find_role(*ui, .TEXT_EDITOR));
        frame(*ui);
        send_composition(*ui, "p\nq", commit = true);
        frame(*ui);
        expect_equal(contents(*b.edit).count, 9); // the editor kept its break
    } @test
}
