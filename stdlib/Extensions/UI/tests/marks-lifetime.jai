#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Extensions/UI";
    #import "Extensions/Testing";

    build_editor :: (edit: *Text_Edit) {
        for column(.{ grow = 1 }) text_editor(edit);
    }

    set_marks_copies_the_marks_for_painting :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);
        edit: Text_Edit;

        defer free(*edit);
        set_contents(*edit, "abc");
        mount(*ui, *edit, build_editor);

        marks := Text_Mark.[.{ start = 0, end = 3, color = rgb(231, 17, 44) }];

        set_marks(*edit, marks);

        // The marks are copied: later reuse of the caller's memory cannot change paint.
        marks[0].color = rgb(12, 34, 56);
        frame(*ui);
        found := false;
        for ui.draw.cmds if it.kind == .RECT && it.color == rgb(231, 17, 44) found = true;

        expect(found);
    } @test
}
