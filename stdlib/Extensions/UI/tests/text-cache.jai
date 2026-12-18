// The text cache: a string measured and drawn is shaped once and kept, and what is looked up per
// glyph is counted in `ui.text`. Nothing here measures time.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Font";

    Labels :: struct {
        count: int;
        same: string; // every row has this text when set
    }

    build_labels :: (labels: *Labels) {
        for column() {
            for 0..labels.count - 1 {
                label(ifx labels.same.count then labels.same else tprint("row %", 1000 + it));
            }
        }
    }

    // How many glyphs were looked up to build and draw the rows.
    lookups_for :: (given: Labels) -> int {
        labels := given;
        ui := headless(.{ width = 400, height = 40.0 * labels.count });

        defer free(*ui);

        mount(*ui, *labels, build_labels);
        frame(*ui);

        return ui.text.glyph_lookups;
    }

    a_row_looks_each_glyph_up_once_for_measuring_and_drawing :: () {
        few := lookups_for(Labels.{ count = 100 });
        many := lookups_for(Labels.{ count = 1100 });

        per_row := (many - few) / 1000;

        // "row 1000" is eight glyphs.
        expect(per_row <= 8, tprint("% glyph lookups a row", per_row));
    } @test

    rows_with_the_same_text_share_one_shaped_run :: () {
        lookups := lookups_for(Labels.{ count = 1000, same = "Open file" });

        expect(lookups <= 2 * 9, tprint("% glyph lookups for a thousand equal rows", lookups));
    } @test

    text_seen_before_is_not_looked_up_again :: () {
        labels := Labels.{ count = 2 };
        ui := headless(.{ width = 400, height = 100 });

        defer free(*ui);

        mount(*ui, *labels, build_labels);
        frame(*ui);

        first := find(*ui, .{ text = "row 1000" });
        second := find(*ui, .{ text = "row 1001" });

        set_text(first, "row 1001");
        frame(*ui);
        before := ui.text.glyph_lookups;

        set_text(first, "row 1000");
        set_text(second, "row 1001");
        frame(*ui);

        expect_equal(ui.text.glyph_lookups, before);
    } @test

    a_new_scale_shapes_text_again :: () {
        labels := Labels.{ count = 1 };
        ui := headless(.{ width = 400, height = 100 });

        defer free(*ui);

        mount(*ui, *labels, build_labels);
        frame(*ui);
        set_scale(*ui.text, 2);

        before := ui.text.glyph_lookups;
        width := shaped_width(*ui.text, "row 1000", .{});

        expect(ui.text.glyph_lookups > before);
        expect(width > 0);
    } @test

    the_cache_is_bounded :: () {
        ui := headless();
        defer free(*ui);

        for 0..40000 shaped_width(*ui.text, tprint("text number %", it), .{});

        expect(ui.text.runs.count <= 32768, tprint("% runs kept", ui.text.runs.count));
    } @test
}
