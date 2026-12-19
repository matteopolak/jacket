// `click` fails the test when the node it is given is clipped away, instead of dropping the click.
// Ours: the headless click helper reports a node that is scrolled out of view or off the window.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    caught: string;

    remember_failure :: (loc: Source_Code_Location, message: string) -> bool {
        caught = copy_string(message);
        return false;
    }

    click_reports_a_node_that_is_scrolled_out_of_view :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            for scroll(.{ grow = 1 }) {
                for column(.{ gap = 4 }) {
                    for 0..29 label(tprint("row %", it));
                }
            }
        });
        frame(*ui);

        previous := context.assertion_failed;

        context.assertion_failed = remember_failure;
        defer context.assertion_failed = previous;

        click(*ui, find_label(*ui, "row 0")); // in view: no complaint
        expect_equal(caught, "");

        click(*ui, find_label(*ui, "row 29"));
        expect(contains(caught, "clipped away or off-screen"));
        expect(contains(caught, "row 29"));
        free(caught.data);
    } @test

    contains :: (text: string, needle: string) -> bool {
        if needle.count > text.count return false;

        for 0..text.count - needle.count {
            if string.{ needle.count, text.data + it } == needle return true;
        }

        return false;
    }
}
