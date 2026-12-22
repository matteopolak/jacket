// Dragging tabs of a tab_strip: reordering inside a strip, moving to another strip, the insertion mark, and a strip that
// does not take drops.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    // A strip of tabs that are kept in an array of keys; the key is 1 for "one", and so on.
    Strip :: struct {
        names: [..] string;
        keys: [..] u64;
        picked: u64;
        drops: int;
        last_from: *void;
        draggable: bool = true;
        revision: *Signal(int); // the tabs changed
    }

    Strips :: struct {
        left: Strip;
        right: Strip;
    }

    add_tab :: (strip: *Strip, name: string, key: u64) {
        array_add(*strip.names, name);
        array_add(*strip.keys, key);
    }

    index_of_key :: (strip: *Strip, key: u64) -> int {
        for strip.keys if it == key return it_index;

        return -1;
    }

    strip_model :: (strip: *Strip) -> Tab_Strip_Model {
        model := Tab_Strip_Model.{ data = strip };

        model.count = (data: *void) -> int {
            get((cast(*Strip) data).revision);

            return (cast(*Strip) data).keys.count;
        };

        model.item = (data: *void, index: int) -> Tab_Item {
            strip := cast(*Strip) data;

            return .{ key = strip.keys[index], label = strip.names[index] };
        };

        model.select = (data: *void, key: u64) {
            (cast(*Strip) data).picked = key;
        };

        if strip.draggable {
            model.drop = (data: *void, from: *void, key: u64, before: u64) {
                strip := cast(*Strip) data;
                source := cast(*Strip) from;
                at := index_of_key(source, key);

                strip.drops += 1;
                strip.last_from = from;

                name := source.names[at];

                array_ordered_remove_by_index(*source.names, at);
                array_ordered_remove_by_index(*source.keys, at);

                position := ifx before then index_of_key(strip, before) else strip.keys.count;

                array_insert_at(*strip.names, name, position);
                array_insert_at(*strip.keys, key, position);
                set(strip.revision, peek(strip.revision) + 1);
                set(source.revision, peek(source.revision) + 1);
            };
        }

        return model;
    }

    strips_build :: (strips: *Strips) {
        strips.left.revision = signal(0);
        strips.right.revision = signal(0);

        for row(.{ gap = 40, align = .START }) {
            for column(.{ width = 360 }) {
                tab_strip(strip_model(*strips.left));
            }

            for column(.{ width = 360 }) {
                tab_strip(strip_model(*strips.right));
            }
        }
    }

    strips_start :: (strips: *Strips, ui: *UI_State, draggable: bool = true) {
        strips.left.draggable = draggable;
        strips.right.draggable = draggable;

        add_tab(*strips.left, "one", 1);
        add_tab(*strips.left, "two", 2);
        add_tab(*strips.left, "three", 3);
        add_tab(*strips.right, "four", 4);

        ui.* = headless(.{ width = 900, height = 200, system_fonts = true });
        mount(ui, strips, strips_build);
        frame(ui);
    }

    strips_free :: (strips: *Strips, ui: *UI_State) {
        free(ui);

        array_free(strips.left.names);
        array_free(strips.left.keys);
        array_free(strips.right.names);
        array_free(strips.right.keys);
    }

    drag_tab :: (ui: *UI_State, name: string, to: *Node, fx: float, fy: float = 0.5) {
        tab := find_tab_named(ui, name);

        send_mouse_move(ui, tab.rect.x + 8, tab.rect.y + tab.rect.h / 2);
        send_mouse_down(ui);
        frame(ui);
        send_mouse_move(ui, to.rect.x + to.rect.w * fx, to.rect.y + to.rect.h * fy);
        frame(ui);
        frame(ui);
    }

    order :: (strip: *Strip) -> string {
        result: String_Builder;

        for strip.names {
            if it_index append(*result, " ");

            append(*result, it);
        }

        return builder_to_string(*result,, temp);
    }

    dropping_a_tab_on_the_left_half_of_another_puts_it_before :: () {
        strips: Strips;
        ui: UI_State;

        strips_start(*strips, *ui);
        defer strips_free(*strips, *ui);

        drag_tab(*ui, "three", find_tab_named(*ui, "one"), 0.2);
        expect(dragging(*ui) != null);

        send_mouse_up(*ui);
        frame(*ui);

        expect_equal(order(*strips.left), "three one two");
        expect_equal(strips.left.drops, 1);
        expect(strips.left.last_from == *strips.left);
        expect_equal(strips.left.picked, 0); // a drag is no click
        expect(dragging(*ui) == null);
    } @test

    dropping_on_the_right_half_puts_a_tab_after_the_target :: () {
        strips: Strips;
        ui: UI_State;

        strips_start(*strips, *ui);
        defer strips_free(*strips, *ui);

        drag_tab(*ui, "one", find_tab_named(*ui, "two"), 0.8);
        send_mouse_up(*ui);
        frame(*ui);

        expect_equal(order(*strips.left), "two one three");

        drag_tab(*ui, "two", find_tab_named(*ui, "three"), 0.8);
        send_mouse_up(*ui);
        frame(*ui);

        expect_equal(order(*strips.left), "one three two");
    } @test

    dropping_on_the_empty_part_of_a_strip_puts_a_tab_last :: () {
        strips: Strips;
        ui: UI_State;

        strips_start(*strips, *ui);
        defer strips_free(*strips, *ui);

        last := find_tab_named(*ui, "three");
        bar := find_role(*ui, .TAB_LIST, 0);

        require(bar != null);

        tab := find_tab_named(*ui, "one");

        send_mouse_move(*ui, tab.rect.x + 8, tab.rect.y + tab.rect.h / 2);
        send_mouse_down(*ui);
        frame(*ui);
        send_mouse_move(*ui, last.rect.x + last.rect.w + 60, last.rect.y + last.rect.h / 2);
        frame(*ui);
        frame(*ui);
        send_mouse_up(*ui);
        frame(*ui);

        expect_equal(order(*strips.left), "two three one");
    } @test

    a_tab_dropped_on_another_strip_moves_there_with_its_source :: () {
        strips: Strips;
        ui: UI_State;

        strips_start(*strips, *ui);
        defer strips_free(*strips, *ui);

        drag_tab(*ui, "two", find_tab_named(*ui, "four"), 0.2);
        send_mouse_up(*ui);
        frame(*ui);

        expect_equal(order(*strips.left), "one three");
        expect_equal(order(*strips.right), "two four");
        expect(strips.right.last_from == *strips.left);
        expect_equal(strips.left.drops, 0);

        frame(*ui);

        // The moved tab is a tab of the right strip now, and drags from there.
        drag_tab(*ui, "two", find_tab_named(*ui, "one"), 0.8);
        send_mouse_up(*ui);
        frame(*ui);

        expect_equal(order(*strips.left), "one two three");
        expect_equal(order(*strips.right), "four");
    } @test

    the_insertion_mark_is_a_line_between_tabs_and_escape_cancels :: () {
        strips: Strips;
        ui: UI_State;

        strips_start(*strips, *ui);
        defer strips_free(*strips, *ui);

        target := find_tab_named(*ui, "two");

        drag_tab(*ui, "three", target, 0.2);

        expect(drop_target_under_pointer(*ui) == target);
        expect(target.drop_target.mark == .INSERTION);

        send_key(*ui, .ESCAPE);
        frame(*ui);

        expect(dragging(*ui) == null);
        expect_equal(order(*strips.left), "one two three");
    } @test

    a_strip_without_a_drop_procedure_does_not_drag :: () {
        strips: Strips;
        ui: UI_State;

        strips_start(*strips, *ui, draggable = false);
        defer strips_free(*strips, *ui);

        drag_tab(*ui, "three", find_tab_named(*ui, "one"), 0.2);

        expect(dragging(*ui) == null);

        send_mouse_up(*ui);
        frame(*ui);

        expect_equal(order(*strips.left), "one two three");
    } @test

    a_click_still_selects_a_tab :: () {
        strips: Strips;
        ui: UI_State;

        strips_start(*strips, *ui);
        defer strips_free(*strips, *ui);

        click(*ui, find_tab_named(*ui, "two"));
        frame(*ui);

        expect_equal(strips.left.picked, 2);
    } @test

    // Two documents whose key and revision give the same number when added up as `key * 31 + revision`.
    Renamed :: struct {
        names: [2] string;
        revisions: [2] u64;
        changed: *Signal(int);
    }

    a_revised_tab_never_shows_another_documents_tab :: () {
        docs: Renamed;
        docs.names = .["one.txt", "two.txt"];

        ui := headless(.{ width = 500, height = 100 });

        defer free(*ui);

        mount(*ui, *docs, (d: *Renamed) {
            d.changed = signal(0);

            model := Tab_Strip_Model.{ data = d };

            model.count = (data: *void) -> int {
                get((cast(*Renamed) data).changed);
                return 2;
            };

            model.item = (data: *void, i: int) -> Tab_Item {
                d := cast(*Renamed) data;
                return .{ key = cast(u64) i + 1, label = d.names[i], revision = d.revisions[i] };
            };

            tab_strip(model);
        });
        frame(*ui);

        docs.names[0] = "renamed.txt";
        docs.revisions[0] = 31;
        set(docs.changed, 1);
        frame(*ui);

        expect(find_label(*ui, "renamed.txt") != null);
        expect(find_label(*ui, "one.txt") == null);
        expect(find_label(*ui, "two.txt") != null);
        expect(find_label(*ui, "renamed.txt").rect.x < find_label(*ui, "two.txt").rect.x);
    } @test
}
