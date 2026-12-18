// Scrolling a container from code.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    scroll_content_moves_a_list_that_a_child_handles_the_wheel_for :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);
        list: *Node;

        mount(*ui, *list, (l: **Node) {
            l.* = virtual_list(l, (l: **Node) -> int {
                return 100;
            }, (l: **Node, item: *Each_Item) {
                label(tprint("row %", item.key));
            }, .{ row_height = 20 });
        });
        frame(*ui);

        scroll_content(list, 0, 60);
        frame(*ui);
        expect_equal(list.scroll_y, 60.0);
        expect(find_label(*ui, "row 4") != null);
    } @test
}
