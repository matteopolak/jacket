// Typing into an editor does not measure its longest line again for each key: the width is needed to place the
// scrollbars, which only the pointer touches, and a long line typed a character at a time would be shaped from
// its start once per character.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    build_long_line_editor :: (edit: *Text_Edit) {
        for column(.{ grow = 1 }) {
            text_editor(edit);
        }
    }

    typing_leaves_the_line_width_for_the_frame :: () {
        edit: Text_Edit;
        ui := headless(.{ width = 400, height = 200, system_fonts = true });

        defer {
            free(*ui);
            free(*edit);
        }

        // A line too long for the run cache, so each measure of it shapes it again.
        builder: String_Builder;
        for 1..400 append(*builder, "x");

        set_contents(*edit, builder_to_string(*builder,, temp));

        mount(*ui, *edit, build_long_line_editor);
        frame(*ui);
        click(*ui, find_role(*ui, .TEXT_EDITOR));
        frame(*ui);

        before := ui.text.runs_shaped;

        for 1..50 send_text(*ui, "y");

        frame(*ui);

        // The line is shaped to draw and to measure, a few times, and not once per character typed.
        expect(ui.text.runs_shaped - before < 10, tprint("% runs shaped for 50 characters", ui.text.runs_shaped - before));
    } @test
}
