// The debugger in the editor, as headless frames, against the scripted adapter of fake-adapter.sh in
// place of `jacket`. `jacket debug` runs on Linux and macOS.
#if OS == .LINUX || OS == .MACOS {
    #import "Basic";
    #import "String";
    #import "File";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    PROGRAM :: "one\ntwo\nmain :: () {\n    x := 1;\n}\n";

    // An editor on a folder with `main.jai`, whose debugger runs the adapter in `scenario` in place of jacket.
    Session :: struct {
        ui: UI_State;
        ed: Editor;
        source: string;
        log: string;
    }

    open_session :: (t: *Test, session: *Session, scenario: string, width: float = 1100, height: float = 700) {
        root := temp_dir(t);

        session.source = sprint("%/main.jai", root);
        session.log = sprint("%/log", root);
        write_entire_file(session.source, PROGRAM);

        program := tprint("%/fake-jacket", root);
        script := tprint("#!/bin/sh\nexec sh %fake-adapter.sh % % % 3\n", #filepath, scenario, session.log, session.source);

        write_entire_file(program, script);
        POSIX.chmod(to_c_string(program,, temp), 0x1ed);

        session.ui = headless(.{ width = width, height = height });
        mounted(*session.ui, *session.ed, root);
        free(session.ed.debugger.program);
        session.ed.debugger.program = copy_string(program);
        open_document(*session.ed, session.source);
        step(*session.ui);
    }

    close_session :: (session: *Session) {
        free(*session.ui);
        close_editor(*session.ed);
        free(session.source);
        free(session.log);
    }

    // One frame a tenth of a second later.
    step :: (ui: *UI_State) {
        ui.now += 0.1;
        frame(ui);
    }

    // Frames until `done`; the clock moves with them so the poll timer comes due, and the adapter gets time.
    until :: (session: *Session, done: (session: *Session) -> bool) -> bool {
        for 0..1999 {
            step(*session.ui);

            if done(session) return true;

            sleep_milliseconds(5);
        }

        expect(false);

        return false;
    }

    shows :: (session: *Session, label: string) -> bool {
        return find_label(*session.ui, label) != null;
    }

    paused :: (session: *Session) -> bool {
        return session.ed.debugger.client.phase == .STOPPED && shows(session, "s64 n = 3");
    }

    idle :: (session: *Session) -> bool {
        return !debugging(*session.ed);
    }

    console :: (session: *Session) -> string {
        return contents(*session.ed.debugger.output);
    }

    key :: (session: *Session, code: Key_Code, mods: Modifiers = .{}) {
        send_key(*session.ui, code, mods);
        step(*session.ui);
    }

    // The breakpoint lines of the file, from 0.
    breakpoints :: (session: *Session) -> [] int {
        return breakpoint_lines(*session.ed, session.source);
    }

    breakpoints_toggle_by_key_and_gutter_and_stay_on_their_lines :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        node := find_role(*session.ui, .TEXT_EDITOR);

        click(*session.ui, node);
        step(*session.ui);

        doc := active_document(*session.ed);

        move_caret(view(doc), line_start(text_buffer(view(doc)), 3));
        key(*session, .F9);
        expect_equal(breakpoints(*session).count, 1);
        expect_equal(breakpoints(*session)[0], 3);

        // A line typed above moves it with its text.
        move_caret(view(doc), 0);
        send_text(*session.ui, "// a note\n");
        step(*session.ui);
        expect_equal(breakpoints(*session)[0], 4);

        // A file saved and closed keeps it, and shows it again.
        expect(save_document(*session.ed));
        close_document(*session.ed, doc);
        step(*session.ui);
        expect_equal(breakpoints(*session)[0], 4);
        open_document(*session.ed, session.source);
        step(*session.ui);
        expect_equal(breakpoints(*session)[0], 4);
        expect_equal(line_marks(*active_document(*session.ed).edit).count, 1);

        // A click in the gutter takes it away again, without moving the caret.
        editor := find_role(*session.ui, .TEXT_EDITOR);
        line_height := active_document(*session.ed).edit.caret_rect.h;

        send_mouse_move(*session.ui, editor.rect.x + 4, editor.rect.y + 4.5 * line_height);
        send_mouse_down(*session.ui);
        send_mouse_up(*session.ui);
        step(*session.ui);
        expect_equal(breakpoints(*session).count, 0);
    } @Test

    f5_saves_builds_and_shows_the_stopped_line_stack_and_variables :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        doc := active_document(*session.ed);

        click(*session.ui, find_role(*session.ui, .TEXT_EDITOR));
        step(*session.ui);
        set_contents(view(doc), PROGRAM);
        move_caret(view(doc), 0);
        send_text(*session.ui, "// saved before the build\n");
        step(*session.ui);
        set_breakpoint_lines(*session.ed, session.source, int.[3]);

        key(*session, .F5);
        require(until(*session, paused));

        saved, _ := read_entire_file(session.source,, temp);

        expect(starts_with(saved, "// saved before the build"));
        expect(shows(*session, "frame main  main.jai:3"));
        expect(shows(*session, "Point point = {x = 3, y = 4}"));
        expect(shows(*session, "Paused: breakpoint"));
        expect(contains(console(*session), "hello"));

        // The stopped line is the one the frame names, in the saved text.
        line, _ := caret_position(view(active_document(*session.ed)));

        expect_equal(line, 2);

        bands := 0;

        for line_marks(*active_document(*session.ed).edit) if it.kind == .BACKGROUND bands += 1;

        expect_equal(bands, 1);

        click(*session.ui, find_label(*session.ui, "Point point = {x = 3, y = 4}"));
        require(until(*session, (session: *Session) -> bool {
            return shows(session, "s64 y = 4");
        }));

        key(*session, .F10);
        require(until(*session, (session: *Session) -> bool {
            return shows(session, "Paused: step") && shows(session, "s64 n = 4") && shows(session, "s64 y = 4");
        }));
        line, _ = caret_position(view(active_document(*session.ed)));
        expect_equal(line, 3);

        click(*session.ui, find_label(*session.ui, "Evaluate in the stopped frame"));
        step(*session.ui);
        send_text(*session.ui, "point.x * n");
        key(*session, .ENTER);
        require(until(*session, (session: *Session) -> bool {
            return contains(console(session), "> point.x * n\n21\n");
        }));

        key(*session, .F5);
        require(until(*session, idle));
        expect(shows(*session, "The program exited with code 3"));
        expect(line_marks(*active_document(*session.ed).edit).count == 1);
    } @Test

    breakpoints_toggled_after_an_edit_name_the_lines_of_the_built_program :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        start_debugging(*session.ed);
        require(until(*session, paused));

        doc := active_document(*session.ed);

        move_caret(view(doc), 0);
        insert_text(view(doc), "new\nnew\n");
        sync_doc(doc);
        step(*session.ui);

        // Line 6 of the edited text is line 4 of the built one.
        toggle_breakpoint(*session.ed, session.source, 5);
        require(until(*session, (session: *Session) -> bool {
            text, _ := read_entire_file(session.log,, temp);

            return contains(text, "\"breakpoints\":[{\"line\":4}]");
        }));

        // The stopped line moved down with its text.
        line, _ := caret_position(view(active_document(*session.ed)));
        path, stopped := stopped_at(*session.ed);

        expect(path == session.source && stopped == 4 && line > 0);

        stop_debugging(*session.ed);
        require(until(*session, idle));
    } @Test

    reverting_a_file_keeps_breakpoints_on_their_lines :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        set_breakpoint_lines(*session.ed, session.source, int.[3]);
        write_entire_file(session.source, tprint("new\n%", PROGRAM));
        reload_document(*session.ed, active_document(*session.ed));
        step(*session.ui);
        expect_equal(breakpoints(*session).count, 1);
        expect_equal(breakpoints(*session)[0], 4);
    } @Test

    starting_asks_before_saving_over_a_change_made_outside :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        doc := active_document(*session.ed);

        insert_text(view(doc), "mine\n");
        sync_doc(doc);
        write_entire_file(session.source, "theirs\n");
        start_debugging(*session.ed);
        step(*session.ui);

        text, _ := read_entire_file(session.source,, temp);

        expect_equal(text, "theirs\n");
        expect(!debugging(*session.ed));
        expect(peek(session.ed.question) == .SAVE_OVER);
    } @Test

    restart_ends_the_session_and_starts_another_without_waiting :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        start_debugging(*session.ed);
        require(until(*session, paused));
        restart_debugging(*session.ed);
        expect(session.ed.debugger.client.phase == .ENDING);
        require(until(*session, (session: *Session) -> bool {
            text, _ := read_entire_file(session.log,, temp);

            return find_index_from_right(text, "\"command\":\"initialize\"") > find_index_from_left(text, "\"command\":\"disconnect\"");
        }));
        require(until(*session, paused));
        stop_debugging(*session.ed);
        require(until(*session, idle));
    } @Test

    lines_of_a_file_saved_and_closed_during_a_session_stay_those_of_the_build :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        other := tprint("%/lib.jai", session.ed.root);

        write_entire_file(other, PROGRAM);
        open_document(*session.ed, other);
        step(*session.ui);
        start_debugging(*session.ed);
        require(until(*session, paused));

        open_document(*session.ed, other);

        doc := active_document(*session.ed);

        move_caret(view(doc), 0);
        insert_text(view(doc), "new\nnew\n");
        sync_doc(doc);
        expect(save_document(*session.ed));
        expect_equal(built_line(*session.ed, doc.path, 5), 3);
        close_document(*session.ed, doc);
        expect_equal(built_line(*session.ed, other, 5), 3);
        expect_equal(shown_line(*session.ed, other, 3), 5);
        stop_debugging(*session.ed);
        require(until(*session, idle));
    } @Test

    discarding_changes_puts_breakpoints_back_on_the_lines_of_the_file :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        doc := active_document(*session.ed);

        set_breakpoint_lines(*session.ed, session.source, int.[3]);
        move_caret(view(doc), 0);
        insert_text(view(doc), "new\nnew\n");
        sync_doc(doc);
        step(*session.ui);
        close_document(*session.ed, doc);
        expect_equal(breakpoints(*session)[0], 3);
    } @Test

    saving_as_during_a_session_moves_the_breakpoints_in_the_adapter :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        set_breakpoint_lines(*session.ed, session.source, int.[3]);
        start_debugging(*session.ed);
        require(until(*session, paused));
        change_document_path(*session.ed, active_document(*session.ed), tprint("%/other.jai", session.ed.root));
        require(until(*session, (session: *Session) -> bool {
            text, _ := read_entire_file(session.log,, temp);

            return contains(text, "other.jai\"},\"breakpoints\":[{\"line\":4}]") && contains(text, "main.jai\"},\"breakpoints\":[]");
        }));
        stop_debugging(*session.ed);
        require(until(*session, idle));
    } @Test

    the_console_keeps_no_history_of_old_output :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        entered := enter_ui(*session.ed);

        defer leave_ui(entered);

        chunk := alloc_string(MOST_CONSOLE / 2,, temp);

        for *chunk it.* = #char "a";

        for 0..5 append_console(*session.ed.debugger, chunk);

        expect(session.ed.debugger.output.buffer.length <= MOST_CONSOLE);
        expect(session.ed.debugger.output.buffer.added.count <= 2 * MOST_CONSOLE);
    } @Test

    breakpoints_come_back_with_the_session :: (t: *Test) {
        root := temp_dir(t);
        source := tprint("%/main.jai", root);
        other := tprint("%/lib.jai", root);

        write_entire_file(source, PROGRAM);
        write_entire_file(other, PROGRAM);

        ui := headless(.{ width = 900, height = 600 });
        ed: Editor;

        mounted(*ui, *ed, root);
        open_document(*ed, source);
        set_breakpoint_lines(*ed, source, int.[3]);
        set_breakpoint_lines(*ed, other, int.[1, 2]);
        set_condition(*ed, other, 2, "n == 3");
        Dap.add_watch(*ed.debugger.client, "total + 1");

        // A change that is not saved is not in the file the lines are kept for.
        doc := active_document(*ed);

        insert_text(view(doc), "new\n");
        sync_doc(doc);
        push_ui(*ui);
        save_layout(*ed);
        pop_ui();

        saved := to_json(ed.config,, temp);

        free(*ui);
        close_editor(*ed);

        config, _ := from_json(Config, saved);
        again := headless(.{ width = 900, height = 600 });
        next: Editor;

        mounted_from(*again, *next, root, config);

        defer {
            free(*again);
            close_editor(*next);
        }

        expect_equal(breakpoint_lines(*next, source).count, 1);
        expect_equal(breakpoint_lines(*next, source)[0], 3);
        expect_equal(breakpoint_lines(*next, other).count, 2);
        expect_equal(breakpoints_of(*next, other)[1].condition, "n == 3");
        expect_equal(next.debugger.client.watches[0].expression, "total + 1");
        expect(contains(saved, "lib.jai") && !contains(saved, tprint("%/lib.jai", root)));
    } @Test

    a_condition_typed_at_a_breakpoint_goes_to_the_adapter_and_moves_with_its_line :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        click(*session.ui, find_role(*session.ui, .TEXT_EDITOR));
        step(*session.ui);

        doc := active_document(*session.ed);

        move_caret(view(doc), line_start(text_buffer(view(doc)), 3));
        key(*session, .F9, .{ shift = true });
        send_text(*session.ui, "x > 0");
        key(*session, .ENTER);
        expect(!peek(session.ed.debug_prompt_open));
        expect_equal(breakpoints(*session).count, 1);

        move_caret(view(doc), 0);
        insert_text(view(doc), "new\n");
        sync_doc(doc);
        step(*session.ui);

        point := breakpoints_of(*session.ed, session.source)[0];

        expect(point.line == 4 && point.condition == "x > 0");

        start_debugging(*session.ed);
        require(until(*session, paused));

        log, _ := read_entire_file(session.log,, temp);

        expect(contains(log, "{\"line\":5,\"condition\":\"x > 0\"}"));
        stop_debugging(*session.ed);
        require(until(*session, idle));
    } @Test

    a_watch_shows_its_value_at_each_stop_until_it_is_removed :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        ask_watch(*session.ed);
        step(*session.ui);
        send_text(*session.ui, "point.x * n");
        key(*session, .ENTER);
        expect(shows(*session, "point.x * n"));

        ask_watch(*session.ed);
        step(*session.ui);
        send_text(*session.ui, "boom");
        key(*session, .ENTER);

        start_debugging(*session.ed);
        require(until(*session, (session: *Session) -> bool {
            return shows(session, "point.x * n = 21") && shows(session, "boom = boom is not a variable of this frame");
        }));
        expect(!contains(console(*session), "boom"));

        click(*session.ui, find_label(*session.ui, "Remove this watch"));
        step(*session.ui);
        expect_equal(session.ed.debugger.client.watches.count, 1);
        expect(!shows(*session, "point.x * n = 21"));
        stop_debugging(*session.ed);
        require(until(*session, idle));
        expect(shows(*session, "boom"));
    } @Test

    a_watched_value_opens_into_its_members_and_stays_open_across_a_step :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        Dap.add_watch(*session.ed.debugger.client, "point");
        start_debugging(*session.ed);
        require(until(*session, (session: *Session) -> bool {
            return shows(session, "point = {x = 3, y = 4}") && shows(session, "Open this watch");
        }));
        expect(!shows(*session, "x = 3"));

        click(*session.ui, find_label(*session.ui, "Open this watch"));
        require(until(*session, (session: *Session) -> bool {
            return shows(session, "x = 3") && shows(session, "y = 4");
        }));

        key(*session, .F10);
        require(until(*session, (session: *Session) -> bool {
            return session.ed.debugger.client.phase == .STOPPED && shows(session, "s64 n = 4") && shows(session, "x = 3");
        }));

        click(*session.ui, find_label(*session.ui, "Close this watch"));
        step(*session.ui);
        expect(!shows(*session, "x = 3"));
        stop_debugging(*session.ed);
        require(until(*session, idle));
        expect(shows(*session, "point"));
    } @Test

    a_variable_takes_a_value_typed_over_it :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        start_debugging(*session.ed);
        require(until(*session, paused));

        // The field starts with the value selected, so typing replaces it.
        set_value :: (session: *Session, row: string, value: string) {
            right_click(*session.ui, find_label(*session.ui, row));
            click(*session.ui, find_label(*session.ui, "Set Value…"));
            step(*session.ui);
            send_text(*session.ui, value);
            key(session, .ENTER);
        }

        set_value(*session, "s64 n = 3", "9");
        require(until(*session, (session: *Session) -> bool {
            return shows(session, "s64 n = 9");
        }));

        // A refused value leaves the old one, and the console says why.
        set_value(*session, "s64 n = 9", "boom");
        require(until(*session, (session: *Session) -> bool {
            return contains(console(session), "n: boom is not a variable of this frame");
        }));
        expect(shows(*session, "s64 n = 9"));

        // Escape writes nothing.
        right_click(*session.ui, find_label(*session.ui, "s64 n = 9"));
        click(*session.ui, find_label(*session.ui, "Set Value…"));
        step(*session.ui);
        send_text(*session.ui, "5");
        key(*session, .ESCAPE);
        expect(shows(*session, "s64 n = 9"));

        sent, _ := read_entire_file(session.log,, temp);

        expect(!contains(sent, "\"value\":\"5\""));
        stop_debugging(*session.ed);
        require(until(*session, idle));
    } @Test

    resting_on_a_name_while_paused_shows_its_value :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        start_debugging(*session.ed);
        require(until(*session, paused));

        // The console is a text editor too; the document's is the one above it.
        node := find_role(*session.ui, .TEXT_EDITOR);
        other := find_role(*session.ui, .TEXT_EDITOR, 1);

        if other && other.rect.y < node.rect.y node = other;

        text := contents(view(active_document(*session.ed)));
        at := find_index_from_left(text, "x := 1");
        word := text_range_rect(*session.ui, node, at, at + 1);

        send_mouse_move(*session.ui, word.x + word.w / 4, word.y + word.h / 2);
        require(until(*session, (session: *Session) -> bool {
            return shows(session, "x = 21");
        }));
        stop_debugging(*session.ed);
        require(until(*session, idle));
    } @Test

    the_stack_lists_threads_with_the_selected_ones_frames_under_it :: (t: *Test) {
        ed: Editor;
        client := *ed.debugger.client;

        defer {
            array_free(client.threads);
            array_free(client.frames);
        }

        array_add(*client.threads, .{ 1, "main" });
        array_add(*client.threads, .{ 2, "worker" });
        array_add(*client.threads, .{ 3, "idle" });
        array_add(*client.frames, .{ name = "step" });
        array_add(*client.frames, .{ name = "work" });
        client.thread = 2;

        expect_equal(stack_row_count(*ed), 5);

        rows: String_Builder;

        rows.allocator = temp;

        for 0..stack_row_count(*ed) - 1 {
            thread, frame := stack_row(*ed, it);

            print_to_builder(*rows, "%/% ", thread, frame);
        }

        // Each row is a thread or a frame, by its index.
        expect_equal(builder_to_string(*rows,, temp), "0/-1 1/-1 -1/0 -1/1 2/-1 ");

        // With one thread the rows are its frames alone.
        client.threads.count = 1;
        client.thread = 1;

        thread, frame := stack_row(*ed, 1);

        expect(stack_row_count(*ed) == 2 && thread == -1 && frame == 1);
    } @Test

    a_name_and_its_members_are_one_expression :: (t: *Test) {
        text := "y := a.b_2.c + 3.5;";
        at := find_index_from_left(text, "c +");

        expect_equal(expression_at(text, at, at + 1), "a.b_2.c");
        expect_equal(expression_at(text, find_index_from_left(text, "b_2"), find_index_from_left(text, ".c")), "a.b_2");
        expect_equal(expression_at(text, find_index_from_left(text, "3"), find_index_from_left(text, "3") + 1), "");
    } @Test

    the_hover_forgets_an_editor_that_is_taken_down :: (t: *Test) {
        session: Session;

        open_session(t, *session, "normal");
        defer close_session(*session);

        node := find_role(*session.ui, .TEXT_EDITOR);
        word := text_range_rect(*session.ui, node, 0, 1);

        send_mouse_move(*session.ui, word.x + word.w / 2, word.y + word.h / 2);
        step(*session.ui);
        expect(session.ed.mouse_hover.node != null);

        other := tprint("%/other.jai", session.ed.root);

        write_entire_file(other, PROGRAM);
        open_document(*session.ed, other);
        step(*session.ui);
        expect(session.ed.mouse_hover.node == null);
    } @Test

    a_failed_build_is_read_in_the_console :: (t: *Test) {
        session: Session;

        open_session(t, *session, "no-build");
        defer close_session(*session);

        key(*session, .F5);
        require(until(*session, idle));
        expect(contains(console(*session), "error: unknown name"));
        expect(starts_with(session.ed.debugger.client.ended, "Cannot debug: the build failed"));
        expect(shows(*session, "Cannot debug: the build failed; the debug console has the compiler's messages"));
    } @Test

    an_adapter_that_dies_leaves_the_editor_ready_to_start_again :: (t: *Test) {
        session: Session;

        open_session(t, *session, "dies");
        defer close_session(*session);

        key(*session, .F5);
        require(until(*session, idle));
        expect(contains(console(*session), "the adapter crashed"));
        expect(shows(*session, "Start"));
    } @Test

    POSIX :: #import "POSIX";
}
