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
    } @test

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
    } @test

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
    } @test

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
    } @test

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
    } @test

    replacing_all_the_text_puts_the_carets_at_the_start :: () {
        app: Two_Views;

        defer free(*app.right);
        defer free(*app.left);

        views_of(*app, "some text");
        move_caret(*app.right, 6);
        set_contents(*app.left, "other");

        expect_equal(app.right.cursor, 0);
        expect_equal(contents(*app.right), "other");
    } @test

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
    } @test
}
