// Ours: a border wider than a small node is shrunk to the node instead of stopping the program.
#import "Basic";
T :: #import "Treemap";
M :: #import "Math";

border :: (corner: M.Vector2, outer_dimensions: M.Vector2, node: *T.Treemap_Node, parent: *T.Display_Node, border_values: *[4] float) {
    for *border_values.* it.* = 2;
}

main :: () {
    tree: T.Treemap;
    root := T.add_node(*tree, "root", null);
    small := T.add_node(*tree, "small", root);
    large := T.add_node(*tree, "large", root);
    inner := T.add_node(*tree, "inner", small);

    large.size = 100000;
    inner.size = 1;
    T.recompute_if_dirty(*tree);
    display := T.init_treemap_display(*tree);

    T.recompute_if_dirty(*display, .{ 100, 100 }, border_proc = border);

    for display.nodes {
        assert(it.size.x >= 0 && it.size.y >= 0);
        assert(it.border[0] >= 0 && it.border[0] + it.border[2] <= it.size.x + 0.001);
        assert(it.border[1] >= 0 && it.border[1] + it.border[3] <= it.size.y + 0.001);
    }

    print("ok\n");
}

//= stdout
//| ok
