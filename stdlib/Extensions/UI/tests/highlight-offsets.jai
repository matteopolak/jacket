// Ours: a highlight procedure is told where each line starts in the whole text, and gets the options' data pointer.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Seen_Lines :: struct {
        edit: Text_Edit;
        starts: [..] int;
        lines: [..] string;
    }

    record_line :: (line: string, line_start: int, data: *void, spans: *[..] Highlight_Span) {
        seen := cast(*Seen_Lines) data;

        array_add(*seen.starts, line_start);
        array_add(*seen.lines, line);
    }

    highlight_gets_the_line_start_and_data :: () {
        ui := headless(.{ width = 300, height = 200, system_fonts = true });

        defer free(*ui);

        seen: Seen_Lines;

        defer {
            free(*seen.edit);
            array_free(seen.starts);
            array_free(seen.lines);
        }

        set_contents(*seen.edit, "ab\ncde\nf");

        mount(*ui, *seen, (seen: *Seen_Lines) {
            text_editor(*seen.edit, .{ highlight = record_line, highlight_data = seen });
        });
        frame(*ui);

        expect(seen.starts.count >= 3);
        expect_equal(seen.starts[0], 0);
        expect_equal(seen.starts[1], 3);
        expect_equal(seen.starts[2], 7);
        expect_equal(seen.lines[1], "cde");
    } @test
}
