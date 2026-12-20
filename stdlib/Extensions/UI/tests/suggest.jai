// The suggestion list: filtering, ordering, keys, the side panel and what the popup leaves to the text beneath it.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Suggest_Probe :: struct {
        accepted: int = -1;
        selected: int = -1;
        closed: int;
        docs_for: int = -1;
        docs_built: int;
        edit: Text_Edit;
    }

    open_suggest :: (ui: *UI_State, probe: *Suggest_Probe, items: [] Suggest_Item, options: Suggest_Options = .{}) -> Popup {
        opened := options;

        opened.on_accept = suggest_pick(probe, (p: *Suggest_Probe, id: int) {
            p.accepted = id;
        });
        opened.on_select = suggest_pick(probe, (p: *Suggest_Probe, id: int) {
            p.selected = id;
        });
        opened.on_close = handler(probe, (p: *Suggest_Probe) {
            p.closed += 1;
        });

        frame(ui);

        list := suggest_list(ui, .{ 20, 40, 0, 20 }, items, opened);

        frame(ui);

        return list;
    }

    suggest_probe_docs :: (probe: *Suggest_Probe) -> Suggest_Docs {
        return suggest_docs(probe, (p: *Suggest_Probe, id: int, width: float) {
            p.docs_for = id;
            p.docs_built += 1;
            label(tprint("docs for %", id), .{ wrap_width = width });
        });
    }

    suggest_sample :: () -> [5] Suggest_Item {
        return .[
            .{ label = "request_path", detail = "(ed: *Editor) -> string", kind = .FUNCTION, sort_text = "2request_path", id = 100 },
            .{ label = "request_close", detail = "(ed: *Editor)", kind = .FUNCTION, sort_text = "1request_close", id = 101 },
            .{ label = "requested", detail = "bool", kind = .VARIABLE, sort_text = "3requested", id = 102 },
            .{ label = "Request_Kind", kind = .ENUM, sort_text = "1request_close", id = 103 },
            .{ label = "REQUEST_LIMIT", detail = "int", kind = .CONSTANT, sort_text = "4request_limit", id = 104 },
        ];
    }

    items_follow_their_sort_text_keeping_the_given_order_among_equals :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items := suggest_sample();
        list := open_suggest(*ui, *probe, items);

        // The first row is the one with the smallest sort text, and of the two that tie the one the server listed first.
        expect_equal(suggest_selected(list), 101);
        suggest_move(list, 1);
        expect_equal(suggest_selected(list), 103);
        suggest_move(list, 1);
        expect_equal(suggest_selected(list), 100);
        suggest_move(list, 1);
        expect_equal(suggest_selected(list), 102);
        suggest_move(list, 1);
        expect_equal(suggest_selected(list), 104);
    } @test

    items_keep_the_order_given_when_one_has_no_sort_text :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items: [3] Suggest_Item = .[.{ label = "zeta", sort_text = "1", id = 1 }, .{ label = "alpha", id = 2 }, .{ label = "beta", sort_text = "0", id = 3 }];
        list := open_suggest(*ui, *probe, items);

        expect_equal(suggest_selected(list), 1);
        suggest_move(list, 1);
        expect_equal(suggest_selected(list), 2);
        suggest_move(list, 1);
        expect_equal(suggest_selected(list), 3);
    } @test

    the_query_filters_by_letters_in_order_and_keeps_the_order :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items := suggest_sample();
        list := open_suggest(*ui, *probe, items);

        expect_equal(suggest_shown(list), 5);
        expect_equal(suggest_query(list, "req"), 5);
        expect_equal(suggest_query(list, "rqpath"), 1);
        frame(*ui);
        expect(find_label(*ui, "request_path") != null);
        expect(find_label(*ui, "request_close") == null);

        expect_equal(suggest_query(list, "RC"), 1);
        expect_equal(suggest_selected(list), 101);
        expect_equal(suggest_query(list, "zzz"), 0);
        expect_equal(suggest_selected(list), -1);
    } @test

    filter_text_stands_in_for_the_label :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items: [2] Suggest_Item = .[.{ label = "identity", filter_text = "id_fn", id = 1 }, .{ label = "index", id = 2 }];
        list := open_suggest(*ui, *probe, items, .{ query = "id_f" });

        expect_equal(suggest_shown(list), 1);
        expect_equal(suggest_selected(list), 1);
        expect_equal(suggest_query(list, "ind"), 1);
        expect_equal(suggest_selected(list), 2);
    } @test

    matched_letters_are_the_ones_in_order :: () {
        matched := palette_matches("request_path", "rqpath");

        expect(matched[0] && matched[2] && !matched[1]);
        expect(matched[8] && matched[11]);

        count := 0;

        for matched if it count += 1;

        expect_equal(count, 6);
    } @test

    kinds_have_their_own_icons_and_colours :: () {
        ui := headless();

        defer free(*ui);
        push_ui(*ui);

        defer pop_ui();

        // The numbers are the language server protocol's.
        expect(cast(Suggest_Kind) 3 == .FUNCTION && cast(Suggest_Kind) 6 == .VARIABLE && cast(Suggest_Kind) 21 == .CONSTANT && cast(Suggest_Kind) 25 == .TYPE_PARAMETER);

        expect(suggest_icon(.FUNCTION) == suggest_icon(.METHOD));
        expect(suggest_icon(.STRUCT) == suggest_icon(.CLASS));
        expect(suggest_icon(.FIELD) == suggest_icon(.PROPERTY));
        expect(suggest_icon(.FOLDER) == .FOLDER && suggest_icon(.FILE) == .FILE);

        // Every kind a language server names has an icon, and the ones that mean different things are told apart.
        for kind: 1..25 expect(suggest_icon(cast(Suggest_Kind) kind) != .NONE);

        distinct := Suggest_Kind.[.FUNCTION, .VARIABLE, .FIELD, .STRUCT, .INTERFACE, .ENUM, .ENUM_MEMBER, .CONSTANT, .KEYWORD, .SNIPPET, .MODULE, .EVENT, .OPERATOR];

        for a, ai: distinct {
            for b, bi: distinct {
                if ai != bi expect(suggest_icon(a) != suggest_icon(b));
            }
        }

        t := theme();

        expect(suggest_color(.FUNCTION) == t.syntax_function);
        expect(suggest_color(.FIELD) == t.syntax_property);
        expect(suggest_color(.STRUCT) == t.syntax_type && suggest_color(.ENUM) == t.syntax_type);
        expect(suggest_color(.CONSTANT) == t.syntax_constant);
        expect(suggest_color(.KEYWORD) == t.syntax_keyword);
        expect(suggest_color(.ENUM_MEMBER) == t.syntax_enum_member);
        expect(suggest_color(.VARIABLE) != suggest_color(.FUNCTION));
    } @test

    every_theme_colours_the_kinds_apart :: () {
        ui := headless();

        defer free(*ui);
        push_ui(*ui);

        defer pop_ui();

        for bundled_themes() {
            set_theme(bundled_theme(it.id));

            t := theme();

            expect(suggest_color(.FUNCTION) != t.surface_overlay);
            expect(suggest_color(.FUNCTION) != suggest_color(.KEYWORD) || suggest_color(.FUNCTION) != suggest_color(.FIELD));
            expect(suggest_color(.VARIABLE).a > 0 && suggest_color(.STRUCT).a > 0);
        }
    } @test

    the_popup_has_no_text_field_and_leaves_typing_to_the_text_beneath :: () {
        ui := headless(.{ width = 900, height = 600, system_fonts = true });

        defer free(*ui);

        probe: Suggest_Probe;

        defer free(*probe.edit);
        set_contents(*probe.edit, "req");
        move_caret(*probe.edit, 3);

        mount(*ui, *probe, (p: *Suggest_Probe) {
            text_editor(*p.edit);
        });
        frame(*ui);
        focus_node(*ui, find_role(*ui, .TEXT_EDITOR));

        items := suggest_sample();
        list := open_suggest(*ui, *probe, items, .{ query = "req" });

        expect(is_open(list));
        expect(find_role(*ui, .TEXT_FIELD) == null);
        expect_equal(open_popup_count(*ui), 1);

        send_text(*ui, "uest");
        frame(*ui);

        expect_equal(contents(*probe.edit), "request");
        expect(is_open(list));

        // The keys the list does not use reach the text.
        send_key(*ui, .BACKSPACE);
        frame(*ui);
        expect_equal(contents(*probe.edit), "reques");
    } @test

    the_keys_move_the_highlight_and_enter_or_tab_accept :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items := suggest_sample();
        list := open_suggest(*ui, *probe, items);

        expect_equal(probe.selected, 101);

        send_key(*ui, .ARROW_DOWN);
        frame(*ui);
        expect_equal(suggest_selected(list), 103);
        expect_equal(probe.selected, 103);
        expect_equal(find_label(*ui, "Request_Kind").value, "selected");
        expect_equal(find_label(*ui, "request_close").value, "");

        send_key(*ui, .ARROW_UP);
        send_key(*ui, .ARROW_UP);
        frame(*ui);

        // Up from the first row wraps to the last.
        expect_equal(suggest_selected(list), 104);

        send_key(*ui, .PAGE_UP);
        frame(*ui);
        expect_equal(suggest_selected(list), 101);

        send_key(*ui, .PAGE_DOWN);
        frame(*ui);
        expect_equal(suggest_selected(list), 104);

        send_key(*ui, .TAB);
        frame(*ui);
        expect_equal(probe.accepted, 104);
        expect(!is_open(list));
        expect_equal(probe.closed, 1);

        probe.accepted = -1;
        list = open_suggest(*ui, *probe, items);
        send_key(*ui, .ENTER);
        frame(*ui);
        expect_equal(probe.accepted, 101);
    } @test

    escape_closes_without_accepting :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items := suggest_sample();
        list := open_suggest(*ui, *probe, items);

        send_key(*ui, .ESCAPE);
        frame(*ui);

        expect(!is_open(list));
        expect_equal(probe.accepted, -1);
        expect_equal(probe.closed, 1);
    } @test

    enter_goes_to_the_text_when_nothing_matches :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items := suggest_sample();
        list := open_suggest(*ui, *probe, items);

        suggest_query(list, "zzz");
        send_key(*ui, .ENTER);
        frame(*ui);

        expect_equal(probe.accepted, -1);
    } @test

    a_click_accepts_the_row :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items := suggest_sample();
        list := open_suggest(*ui, *probe, items);

        click(*ui, find_label(*ui, "requested"));
        frame(*ui);

        expect_equal(probe.accepted, 102);
        expect(!is_open(list));
    } @test

    a_click_on_a_row_leaves_the_focus_in_the_text :: () {
        ui := headless(.{ width = 900, height = 600, system_fonts = true });

        defer free(*ui);

        probe: Suggest_Probe;

        defer free(*probe.edit);
        set_contents(*probe.edit, "re");

        mount(*ui, *probe, (p: *Suggest_Probe) {
            text_editor(*p.edit);
        });
        frame(*ui);

        editor := find_role(*ui, .TEXT_EDITOR);

        focus_node(*ui, editor);

        items := suggest_sample();
        list := open_suggest(*ui, *probe, items);

        // A press on the bare list, away from any row, must not take the keyboard.
        expect(ui.focus == editor);
        click(*ui, find_label(*ui, "requested"));
        frame(*ui);
        expect(ui.focus == editor);
        expect(!is_open(list));
    } @test

    a_click_outside_closes_it_and_reaches_what_is_under :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        pressed := 0;

        mount(*ui, *pressed, (n: *int) {
            button("Under", .{ on_click = handler(n, (n: *int) {
                n.* += 1;
            }) });
        });

        items := suggest_sample();
        list := open_suggest(*ui, *probe, items);

        click(*ui, find_label(*ui, "Under"));
        frame(*ui);

        expect(!is_open(list));
        expect_equal(pressed, 1);
    } @test

    the_list_shows_ten_rows_and_scrolls_to_the_highlight :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items: [..] Suggest_Item;
        items.allocator = temp;

        for 0..29 array_add(*items, .{ label = tprint("name_%", it), id = it });

        list := open_suggest(*ui, *probe, items);

        expect(find_label(*ui, "name_0") != null);
        expect(find_label(*ui, "name_29") == null);

        suggest_move(list, -1, true);
        frame(*ui);
        expect_equal(suggest_selected(list), 29);
        expect(find_label(*ui, "name_29") != null);
        expect(find_label(*ui, "name_0") == null);

        node := find_label(*ui, "name_29");
        height := node.rect.h;

        expect(height > 0 && height < 30);
    } @test

    the_panel_shows_the_docs_of_the_highlighted_item :: () {
        ui := headless(.{ width = 1400, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items := suggest_sample();
        list := open_suggest(*ui, *probe, items, .{ docs = suggest_probe_docs(*probe) });

        expect(find_label(*ui, "docs for 101") != null);
        expect_equal(probe.docs_for, 101);

        send_key(*ui, .ARROW_DOWN);
        frame(*ui);
        expect(find_label(*ui, "docs for 103") != null);
        expect(find_label(*ui, "docs for 101") == null);

        // The panel is right of the list.
        row := find_label(*ui, "Request_Kind");
        docs := find_label(*ui, "docs for 103");

        expect(docs.rect.x >= row.rect.x + row.rect.w);

        built := probe.docs_built;

        suggest_refresh_docs(list);
        frame(*ui);
        expect_equal(probe.docs_built, built + 1);
    } @test

    ctrl_or_cmd_space_toggles_the_panel :: () {
        ui := headless(.{ width = 1400, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items := suggest_sample();
        list := open_suggest(*ui, *probe, items, .{ docs = suggest_probe_docs(*probe) });

        expect(find_label(*ui, "docs for 101") != null);

        send_key(*ui, .SPACEBAR, .{ ctrl = true });
        frame(*ui);
        expect(find_label(*ui, "docs for 101") == null);

        send_key(*ui, .SPACEBAR, .{ super = true });
        frame(*ui);
        expect(find_label(*ui, "docs for 101") != null);
        expect(is_open(list));
    } @test

    the_panel_goes_left_when_the_right_has_no_room_and_below_when_neither_has :: () {
        // The list and the panel do not fit right of x = 520 in a window 1000 wide, but the panel fits left of the list.
        ui := headless(.{ width = 1000, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        items := suggest_sample();

        frame(*ui);

        list := suggest_list(*ui, .{ 520, 40, 0, 20 }, items, .{ docs = suggest_probe_docs(*probe) });

        frame(*ui);

        row := find_label(*ui, "request_close");
        docs := find_label(*ui, "docs for 101");

        expect(row != null && docs != null);
        expect(docs.rect.x + docs.rect.w <= row.rect.x);
        close_popup(list);
        frame(*ui);

        // A window too narrow for the panel on either side puts it under the list.
        narrow := headless(.{ width = 520, height = 700 });

        defer free(*narrow);

        frame(*narrow);

        below := suggest_list(*narrow, .{ 100, 40, 0, 20 }, items, .{ docs = suggest_probe_docs(*probe) });

        frame(*narrow);

        row = find_label(*narrow, "request_close");
        docs = find_label(*narrow, "docs for 101");

        expect(row != null && docs != null);
        expect(docs.rect.y >= row.rect.y + row.rect.h);
        expect(is_open(below));
    } @test

    the_list_opens_under_the_word_and_flips_above_near_the_bottom :: () {
        ui := headless(.{ width = 900, height = 300 });

        defer free(*ui);

        probe: Suggest_Probe;
        items := suggest_sample();

        frame(*ui);

        low := suggest_list(*ui, .{ 100, 280, 0, 20 }, items);

        frame(*ui);

        row := find_label(*ui, "request_close");

        expect(row.rect.y + row.rect.h <= 280);
        close_popup(low);
        frame(*ui);

        high := suggest_list(*ui, .{ 100, 20, 0, 20 }, items);

        frame(*ui);
        row = find_label(*ui, "request_close");
        expect(row.rect.y >= 40);
        expect(is_open(high));
    } @test

    replacing_the_items_keeps_the_query_and_the_highlight :: () {
        ui := headless(.{ width = 900, height = 600 });

        defer free(*ui);

        probe: Suggest_Probe;
        first: [2] Suggest_Item = .[.{ label = "add_one", id = 1 }, .{ label = "add_two", id = 2 }];
        list := open_suggest(*ui, *probe, first, .{ query = "add" });

        suggest_move(list, 1);
        expect_equal(suggest_selected(list), 2);

        more: [3] Suggest_Item = .[.{ label = "add_zero", id = 0 }, .{ label = "add_one", id = 1 }, .{ label = "add_two", id = 2 }];

        expect_equal(suggest_replace(list, more), 3);
        frame(*ui);
        expect_equal(suggest_selected(list), 2);
        expect(find_label(*ui, "add_zero") != null);
    } @test
}
