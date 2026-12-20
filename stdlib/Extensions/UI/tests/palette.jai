// The command palette: typing narrows the list, the keys move and run, Escape closes.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Ran :: struct {
        open: int;
        save: int;
        closed: int;
    }

    palette_commands :: (ran: *Ran) -> [3] Palette_Command {
        return .[
            .{ label = "Open File", shortcut = "Ctrl+O", on_run = handler(ran, (r: *Ran) {
                r.open += 1;
            }) },
            .{ label = "Save File", on_run = handler(ran, (r: *Ran) {
                r.save += 1;
            }) },
            .{ label = "Save All", on_run = handler(ran, (r: *Ran) {
                r.save += 10;
            }) },
        ];
    }

    typing_narrows_the_list_and_enter_runs :: () {
        ui := headless(.{ width = 800, height = 600 });

        defer free(*ui);

        ran: Ran;
        commands := palette_commands(*ran);

        frame(*ui);

        palette := command_palette(*ui, commands);

        frame(*ui);

        expect(find_label(*ui, "Open File") != null);
        expect(find_label(*ui, "Save File") != null);
        expect(find_label(*ui, "Ctrl+O") != null);
        expect_equal(find_label(*ui, "Open File").value, "selected");

        send_text(*ui, "save");
        frame(*ui);

        expect(find_label(*ui, "Open File") == null);
        expect(find_label(*ui, "Save All") != null);

        send_key(*ui, .ARROW_DOWN);
        frame(*ui);
        expect_equal(find_label(*ui, "Save All").value, "selected");

        send_key(*ui, .ENTER);
        frame(*ui);

        expect_equal(ran.save, 10);
        expect(!is_open(palette));
    } @test

    escape_closes_without_running :: () {
        ui := headless(.{ width = 800, height = 600 });

        defer free(*ui);

        ran: Ran;
        commands := palette_commands(*ran);
        options := Palette_Options.{ on_close = handler(*ran, (r: *Ran) {
            r.closed += 1;
        }) };

        frame(*ui);

        palette := command_palette(*ui, commands, options);

        frame(*ui);
        send_key(*ui, .ESCAPE);
        frame(*ui);

        expect(!is_open(palette));
        expect_equal(ran.closed, 1);
        expect_equal(ran.open + ran.save, 0);
    } @test

    clicking_a_line_runs_it :: () {
        ui := headless(.{ width = 800, height = 600 });

        defer free(*ui);

        ran: Ran;
        commands := palette_commands(*ran);

        frame(*ui);
        command_palette(*ui, commands);
        frame(*ui);

        click(*ui, find_label(*ui, "Open File"));
        frame(*ui);

        expect_equal(ran.open, 1);
    } @test

    matching_ignores_case_and_gaps :: () {
        expect(palette_match("Save As", "svas"));
        expect(palette_match("Save As", "SAVE a"));
        expect(!palette_match("Save As", "sa vv"));
        expect(palette_match("anything", ""));
        expect(!palette_match("", "a"));
    } @test

    the_line_count_limits_the_list :: () {
        ui := headless(.{ width = 800, height = 600 });

        defer free(*ui);

        ran: Ran;
        commands := palette_commands(*ran);

        frame(*ui);
        command_palette(*ui, commands, .{ lines = 2 });
        frame(*ui);

        expect(find_label(*ui, "Save File") != null);
        expect(find_label(*ui, "Save All") == null);
    } @test

    Previewed :: struct {
        names: [..] string;
        closed: int;
    }

    moving_the_highlight_previews_the_command :: () {
        ui := headless(.{ width = 800, height = 600 });

        defer free(*ui);

        seen: Previewed;

        defer array_free(seen.names);

        commands: [3] Palette_Command = .[
            .{ label = "Alpha", on_preview = handler(*seen, (s: *Previewed) {
                array_add(*s.names, "Alpha");
            }) },
            .{ label = "Beta", on_preview = handler(*seen, (s: *Previewed) {
                array_add(*s.names, "Beta");
            }) },
            .{ label = "Gamma", on_preview = handler(*seen, (s: *Previewed) {
                array_add(*s.names, "Gamma");
            }) },
        ];

        frame(*ui);

        palette := command_palette(*ui, commands, .{ selected = 1, on_close = handler(*seen, (s: *Previewed) {
            s.closed += 1;
        }) });

        frame(*ui);

        // Opening highlights the asked-for line without previewing it: nothing has changed yet.
        expect_equal(find_label(*ui, "Beta").value, "selected");
        expect_equal(seen.names.count, 0);

        send_key(*ui, .ARROW_DOWN);
        frame(*ui);
        expect_equal(seen.names.count, 1);
        expect_equal(seen.names[0], "Gamma");

        send_key(*ui, .ARROW_UP);
        send_key(*ui, .ARROW_UP);
        frame(*ui);
        expect_equal(seen.names.count, 3);
        expect_equal(seen.names[2], "Alpha");

        // Narrowing the list highlights the first match, which is previewed too.
        send_text(*ui, "gam");
        frame(*ui);
        expect_equal(seen.names[seen.names.count - 1], "Gamma");

        send_key(*ui, .ESCAPE);
        frame(*ui);
        expect(!is_open(palette));
        expect_equal(seen.closed, 1);
    } @test
}
