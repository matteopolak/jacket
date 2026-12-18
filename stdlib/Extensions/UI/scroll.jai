// Scrolling a container from code, for nodes that take the wheel themselves.

// Scrolls a scroll container or a `virtual_list` by `dx` and `dy` points, as the wheel does. A node
// that has an input handler gets the wheel events instead of its scroll container, so its handler
// calls this on the container to pass them on.
//
// - node: the container, from `scroll` or `virtual_list`.
// - dx: points to scroll along x.
// - dy: points to scroll along y.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// list: *Node;
// mount(*ui, *list, (l: **Node) {
//     l.* = virtual_list(l, (l: **Node) -> int {
//         return 100;
//     }, (l: **Node, item: *Each_Item) {
//         label(tprint("row %", item.key));
//     }, .{ row_height = 20 });
// });
// frame(*ui);
// scroll_content(list, 0, 60);
// frame(*ui);
// assert(list.scroll_y == 60);
// ```
scroll_content :: (node: *Node, dx: float, dy: float) {
    scroll_by(node, dx, dy);
}
