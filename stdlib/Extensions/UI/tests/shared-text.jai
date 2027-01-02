// Several views of one text: the buffer, its undo history and its version are shared, while each view keeps
// its own caret, selection and scroll position, and its caret moves through the other views' edits.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    Basic :: #import "Basic";
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Font";

    Two_Views :: struct {
        left: Text_Edit;
        right: Text_Edit;
    }

    two_views_build :: (app: *Two_Views) {
        for row(.{ grow = 1 }) {
            text_editor(*app.left, .{ line_numbers = true });
            text_editor(*app.right, .{ line_numbers = true });
        }
    }

    views_of :: (app: *Two_Views, text: string) {
        set_contents(*app.left, text);
        share_text(*app.right, *app.left);
    }

    a_view_shows_the_text_of_the_one_it_shares :: () {
        app: Two_Views;

        defer free(*app.right);
        defer free(*app.left);

        views_of(*app, "hello world");

        expect_equal(contents(*app.right), "hello world");

        move_caret(*app.right, 5);
        insert_text(*app.right, ",");

        expect_equal(contents(*app.left), "hello, world");
        expect(text_buffer(*app.left).version > 0);
        expect(text_buffer(*app.right) == *app.left.buffer);
    } @Test

    freeing_a_view_leaves_the_owners_text :: () {
        app: Two_Views;

        defer free(*app.left);

        views_of(*app, "kept");
        free(*app.right);

        expect_equal(contents(*app.left), "kept");
        move_caret(*app.left, 0);
        insert_text(*app.left, "still ");
        expect_equal(contents(*app.left), "still kept");
        expect_equal(contents(*app.right), "");
    } @Test

    freeing_the_owner_first_leaves_its_views_empty_and_their_own :: () {
        owner := New(Text_Edit);
        view: Text_Edit;

        defer free(*view);

        set_contents(owner, "gone");
        share_text(*view, owner);
        move_caret(*view, 4);
        free(owner);
        Basic.free(cast(*void) owner);

        expect_equal(contents(*view), "");
        expect_equal(view.cursor, 0);
        insert_text(*view, "mine");
        expect_equal(contents(*view), "mine");
    } @Test

    // Ours: a painted view also watches its text for line widths, which it drops as it leaves: every other view
    // must still be told.
    every_painted_view_leaves_a_freed_owner :: () {
        owner: Text_Edit;
        app: Two_Views;

        defer free(*app.right);
        defer free(*app.left);

        set_contents(*owner, "gone");
        share_text(*app.left, *owner);
        ui := headless(.{ width = 600, height = 200 });

        defer free(*ui);
        mount(*ui, *app, two_views_build);
        frame(*ui);
        share_text(*app.right, *owner); // not painted since
        free(*owner);

        expect_equal(contents(*app.left), "");
        expect_equal(contents(*app.right), "");

        set_contents(*owner, "other text");
        expect_equal(contents(*app.right), "");
        free(*owner);
    } @Test

    every_painted_view_follows_an_owner_that_shares_another_text :: () {
        owner: Text_Edit;
        other: Text_Edit;
        app: Two_Views;

        defer free(*other);
        defer free(*app.right);
        defer free(*app.left);

        set_contents(*owner, "first");
        set_contents(*other, "second");
        share_text(*app.left, *owner);
        ui := headless(.{ width = 600, height = 200 });

        defer free(*ui);
        mount(*ui, *app, two_views_build);
        frame(*ui);
        share_text(*app.right, *owner);
        share_text(*owner, *other);

        expect_equal(contents(*app.left), "second");
        expect_equal(contents(*app.right), "second");
        free(*owner);
    } @Test

    carets_move_through_the_other_views_edits :: () {
        app: Two_Views;

        defer free(*app.right);
        defer free(*app.left);

        views_of(*app, "one two three");

        move_caret(*app.left, 8); // before "three"
        move_caret(*app.right, 4);
        move_caret(*app.right, 7, extend = true); // "two" selected

        // Text typed before both carets pushes them along.
        move_caret(*app.left, 0);
        insert_text(*app.left, ">> ");

        expect_equal(app.right.cursor, 10);
        expect_equal(app.right.anchor, 7);
        expect_equal(selected_text(*app.right), "two");

        // Text typed at a caret of the other view stays after it.
        move_caret(*app.left, 7);
        insert_text(*app.left, "!");

        expect_equal(app.right.anchor, 7);
        expect_equal(app.right.cursor, 11);

        // Erasing text around a caret leaves it where the text was.
        move_caret(*app.left, 3);
        move_caret(*app.left, 8, extend = true);
        delete_selection(*app.left);

        expect_equal(app.right.anchor, 3);
        expect_equal(app.right.cursor, 6);
        expect_equal(contents(*app.right), ">> two three");
        expect_equal(selected_text(*app.right), "two");
    } @Test

    undo_is_shared_and_puts_each_caret_in_place :: () {
        app: Two_Views;

        defer free(*app.right);
        defer free(*app.left);

        views_of(*app, "abc");

        move_caret(*app.right, 3);
        insert_text(*app.right, "d");
        move_caret(*app.left, 0);

        // Undoing from the other view takes back the typed letter.
        expect(undo_edit(*app.left));
        expect_equal(contents(*app.right), "abc");
        expect_equal(app.right.cursor, 3);
        expect_equal(app.left.cursor, 3);

        expect(redo_edit(*app.right));
        expect_equal(contents(*app.left), "abcd");
    } @Test

    replacing_all_the_text_puts_the_carets_at_the_start :: () {
        app: Two_Views;

        defer free(*app.right);
        defer free(*app.left);

        views_of(*app, "some text");
        move_caret(*app.right, 6);
        set_contents(*app.left, "other");

        expect_equal(app.right.cursor, 0);
        expect_equal(contents(*app.right), "other");
    } @Test

    typing_in_one_widget_shows_in_the_other_and_scrolling_is_separate :: () {
        app: Two_Views;

        defer free(*app.right);
        defer free(*app.left);

        long: [..] u8;

        defer array_free(long);

        for 0..79 {
            line := tprint("line %\n", it);

            for line array_add(*long, it);
        }

        views_of(*app, string.{ long.count, long.data });

        ui := headless(.{ width = 600, height = 200 });

        defer free(*ui);
        mount(*ui, *app, two_views_build);
        frame(*ui);

        left := find_role(*ui, .TEXT_EDITOR, 0);
        right := find_role(*ui, .TEXT_EDITOR, 1);

        require(left != null && right != null);

        // The right view scrolls to its end; the left view stays where it was.
        click(*ui, right);
        frame(*ui);
        move_caret(*app.right, text_buffer(*app.right).length);
        frame(*ui);
        frame(*ui);

        expect(app.right.scroll_y > 100);
        expect(app.left.scroll_y == 0);

        // Typing into the right view changes the text the left one shows without moving it.
        send_text(*ui, "Z");
        frame(*ui);
        frame(*ui);

        expect_equal(text_buffer(*app.left).length, text_buffer(*app.right).length);
        expect(app.left.scroll_y == 0);
        expect_equal(app.left.cursor, 0);
        expect(app.right.cursor == text_buffer(*app.right).length);

        // Its caret and selection signals changed with the text, so the widget repaints.
        left_line, left_column := caret_position(*app.left);

        expect_equal(left_line, 0);
        expect_equal(left_column, 0);
    } @Test

    sharing_an_owner_takes_its_views_along :: () {
        first: Text_Edit;
        second: Text_Edit;
        third: Text_Edit;

        defer free(*first);
        defer free(*second);
        defer free(*third);

        set_contents(*first, "first");
        set_contents(*third, "third");
        share_text(*second, *first);
        share_text(*first, *third);

        expect(text_buffer(*second) == text_buffer(*third));
        expect_equal(contents(*second), "third");
        move_caret(*second, 0);
        insert_text(*second, "the ");
        expect_equal(contents(*first), "the third");
        expect_equal(contents(*third), "the third");
    } @Test

    sharing_an_owner_into_its_own_view_changes_nothing :: () {
        owner: Text_Edit;
        view: Text_Edit;

        defer free(*view);
        defer free(*owner);

        set_contents(*owner, "text");
        share_text(*view, *owner);
        share_text(*owner, *view);

        expect(text_buffer(*view) == *owner.buffer);
        expect_equal(contents(*owner), "text");
        move_caret(*view, 4);
        insert_text(*view, "s");
        expect_equal(contents(*owner), "texts");
        expect(undo_edit(*owner));
        expect_equal(contents(*view), "text");
    } @Test

    a_caret_moved_to_another_text_stays_between_characters :: () {
        owner: Text_Edit;
        view: Text_Edit;

        defer free(*view);
        defer free(*owner);

        set_contents(*view, "abc");
        move_caret(*view, 2);
        set_contents(*owner, "a€c"); // the sign is three bytes, from 1 to 4
        share_text(*view, *owner);

        expect_equal(view.cursor, 1);
        expect_equal(view.anchor, 1);
    } @Test

    // Three edits and every sequence of sharing, editing, undoing and freeing, checked against a model of who shows
    // whose text. One part of `PARTS` of the sequences, so that the tests of the parts run side by side.
    check_orders :: (part: int) {
        PARTS :: 4;
        COUNT :: 3;
        STEPS :: 4;
        SHARE :: COUNT * COUNT; // operations from 0: share `a` with `b` (nothing when they are one), then one per edit
        EDIT :: SHARE;
        UNDO :: EDIT + COUNT;
        FREE :: UNDO + COUNT;
        OPERATIONS :: FREE + COUNT;

        sequences := 1;

        for 1..STEPS sequences *= OPERATIONS;

        for sequence: part * sequences / PARTS..(part + 1) * sequences / PARTS - 1 {
            edits: [COUNT] Text_Edit;
            owner: [COUNT] int;
            text: [COUNT] string; // of the edits that own one
            history: [COUNT][STEPS + 1] string;
            steps: [COUNT] int;

            // Every edit starts with a text of its own and one step to undo.
            for 0..COUNT - 1 {
                owner[it] = it;
                insert_text(*edits[it], tprint("%", it));
                text[it] = tprint("%", it);
                history[it][0] = "";
                steps[it] = 1;
            }

            rest := sequence;

            for step: 0..STEPS - 1 {
                operation := rest % OPERATIONS;

                rest /= OPERATIONS;

                if operation < SHARE {
                    view := operation / COUNT;
                    other := operation % COUNT;

                    if view == other continue;

                    share_text(*edits[view], *edits[other]);

                    root := owner[other];

                    if root != view {
                        if owner[view] == view {
                            for 0..COUNT - 1 if owner[it] == view owner[it] = root;
                        } else {
                            owner[view] = root;
                        }
                    }
                } else if operation < UNDO {
                    edit := operation - EDIT;
                    root := owner[edit];

                    move_caret(*edits[edit], text_buffer(*edits[edit]).length); // also ends the undo step
                    insert_text(*edits[edit], tprint("%", step));
                    history[root][steps[root]] = text[root];
                    steps[root] += 1;
                    text[root] = tprint("%1%2", text[root], step);
                } else if operation < FREE {
                    edit := operation - UNDO;
                    root := owner[edit];
                    undone := undo_edit(*edits[edit]);

                    expect(undone == (steps[root] > 0));

                    if steps[root] > 0 {
                        steps[root] -= 1;
                        text[root] = history[root][steps[root]];
                    }
                } else {
                    edit := operation - FREE;

                    free(*edits[edit]);

                    // The views of a freed owner go on with empty texts of their own.
                    for 0..COUNT - 1 {
                        if it == edit || owner[it] != edit continue;

                        owner[it] = it;
                        text[it] = "";
                        steps[it] = 0;
                    }

                    owner[edit] = edit;
                    text[edit] = "";
                    steps[edit] = 0;
                }

                for 0..COUNT - 1 {
                    root := owner[it];
                    ok := text_buffer(*edits[it]) == *edits[root].buffer && contents(*edits[it]) == text[root];
                    ok = ok && edits[it].cursor >= 0 && edits[it].cursor <= text[root].count;

                    if !ok {
                        expect(false, tprint("sequence %, step %, edit %: shows '%', expected '%'", sequence, step, it, contents(*edits[it]), text[root]));
                        return;
                    }
                }
            }

            // Freed from either end.
            for 0..COUNT - 1 free(*edits[ifx sequence & 1 then it else COUNT - 1 - it]);

            reset_temporary_storage();
        }
    }

    every_order_of_sharing_editing_undoing_and_freeing_1 :: () {
        check_orders(0);
    } @Test

    every_order_of_sharing_editing_undoing_and_freeing_2 :: () {
        check_orders(1);
    } @Test

    every_order_of_sharing_editing_undoing_and_freeing_3 :: () {
        check_orders(2);
    } @Test

    every_order_of_sharing_editing_undoing_and_freeing_4 :: () {
        check_orders(3);
    } @Test
}
