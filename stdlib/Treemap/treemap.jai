// Adds a node under `parent` and returns it. The first node has no parent and becomes the root.
// The name is copied.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/treemap.jai:215]
add_node :: (treemap: *Treemap, name: string, parent: *Treemap_Node) -> *Treemap_Node {
    assert(treemap != null);

    if !treemap.root assert(parent == null);
    else {
        assert(parent != null);
        get_index(treemap, parent);
    }

    pointer, locator := B.find_and_occupy_empty_slot(*treemap.nodes);
    pointer.name = copy_string(name);
    pointer.parent = parent;
    pointer.locator = locator;
    if parent array_add(*parent.children, pointer);
    else treemap.root = pointer;

    treemap.dirty = true;

    return pointer;
}

// The position of `node` in a `Treemap_Display`'s `nodes`.
// Sources: [@jblow-stream-2025-03-28-late-night-overhead-map-club, 0:46:30], [@jblow-2023-05-15-treemap-viewer-part-3, 0:27:32], [@jblow-2023-05-15-treemap-viewer-part-4, 0:04:39]
get_index :: inline (treemap: *Treemap, node: *Treemap_Node) -> s64 {
    assert(treemap != null && node != null);
    assert(B.bucket_array_find_pointer(*treemap.nodes, node.locator) == node);
    return cast(s64) node.locator.bucket_index * 1024 + cast(s64) node.locator.slot_index;
}

// Adds up the sizes of every parent and orders children from largest to smallest. Call it after
// adding nodes or changing sizes, before laying out.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/treemap.jai:86]
recompute_if_dirty :: (treemap: *Treemap) {
    assert(treemap != null);
    if !treemap.dirty return;
    if treemap.root weigh(treemap.root);

    treemap.dirty = false;
    treemap.revision += 1;
}

// Makes a display for laying out `treemap`.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/treemap.jai:70]
init_treemap_display :: (treemap: *Treemap) -> Treemap_Display {
    assert(treemap != null);
    return .{ treemap = treemap };
}

// Lays the tree out in a rectangle of `outer_size`, with each node's area proportional to its size,
// and fills `display.nodes`. Does nothing if nothing changed since the last layout, unless `force`.
// The treemap must be up to date first.
//
// ```jai
// treemap: Treemap;
// root := add_node(*treemap, "root", null);
// a := add_node(*treemap, "a", root);
// b := add_node(*treemap, "b", root);
// a.size = 3;
// b.size = 1;
// recompute_if_dirty(*treemap);
// display := init_treemap_display(*treemap);
// recompute_if_dirty(*display, .{ 100, 100 });
// rect := display.nodes[get_index(*treemap, a)];
// area := rect.size.x * rect.size.y;
// assert(area > 7499 && area < 7501);
// ```
//
// - border_proc: called for each node to say how much room it keeps free along each edge for its own frame or label;
//   the children are laid out inside what is left. It fills `border_values` (see `Border_Direction`). Borders wider
//   than the node itself are shrunk to fit it. Without one every border is zero.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/treemap.jai:86]
recompute_if_dirty :: (display: *Treemap_Display, outer_size: Vector2, border_proc: (corner: Vector2, outer_dimensions: Vector2, node: *Treemap_Node, parent: *Display_Node, border_values: *[4] float) = null, force := false) {
    assert(display != null && display.treemap != null && !display.treemap.dirty, "Treemap display requires clean weights");
    assert(outer_size.x >= 0 && outer_size.y >= 0 && Math.is_finite(outer_size.x) && Math.is_finite(outer_size.y));
    // jailint: allow(float_equality): unchanged size: nothing to lay out again
    if !force && !display.dirty && display.outer_size.x == outer_size.x && display.outer_size.y == outer_size.y && display.revision == display.treemap.revision return;

    array_resize(*display.nodes, display.treemap.nodes.count);
    for *node: display.nodes node.* = .{};

    display.outer_size = outer_size;
    root := display.treemap.root;
    if root {
        item := *display.nodes[get_index(display.treemap, root)];
        item.node = root;
        item.size = outer_size;
        prepare_border(display, root, border_proc);
        size_children(display.treemap, root, display, border_proc);
    }

    display.dirty = false;
    display.revision = display.treemap.revision;
}

// Lays out the descendants of `root` inside its rectangle, less its border.
// Sources: [@jblow-stream-2023-07-12-treemap-viewer-part-3, 0:07:25], [@jblow-2023-05-15-treemap-viewer-part-3, 1:32:30], [@jblow-2023-05-15-treemap-viewer-part-4, 0:04:43]
size_children :: (treemap: *Treemap, root: *Treemap_Node, display: *Treemap_Display, border_proc: (corner: Vector2, outer_dimensions: Vector2, node: *Treemap_Node, parent: *Display_Node, border_values: *[4] float)) {
    assert(display.treemap == treemap && !treemap.dirty);
    item := display.nodes[get_index(treemap, root)];
    corner := Vector2.{ item.corner.x + item.border[2], item.corner.y + item.border[3] };
    size := Vector2.{ max(cast(float) 0, item.size.x - item.border[0] - item.border[2]), max(cast(float) 0, item.size.y - item.border[1] - item.border[3]) };

    layout_children(root.children, display, corner, size, root.size);

    for child: root.children {
        prepare_border(display, child, border_proc);
        if child.children.count > 0 size_children(treemap, child, display, border_proc);
    }
}

// Places one row of `children` along the short side of the free area, and returns their total weight.
// Sources: [@jblow-stream-2023-07-12-treemap-viewer-part-3, 1:09:50], [@jblow-2023-05-15-treemap-viewer-part-3, 1:32:11], [@jblow-2023-05-15-treemap-viewer-part-4, 0:13:49]
flush_nodes :: (children: [] *Treemap_Node, unsized_cursor: int, child_index: int, display: *Treemap_Display, root_corner: Vector2, fill_weight_total: float64, horizontal: bool, size: Vector2) -> (flushed_node_weight: float64) {
    assert(unsized_cursor >= 0 && child_index >= unsized_cursor && child_index <= children.count);
    weight: float64;
    for index: unsized_cursor..child_index - 1 weight += children[index].size;
    if child_index == unsized_cursor return 0;

    fraction: float64;
    if fill_weight_total > 0 fraction = min(cast(float64) 1, weight / fill_weight_total);

    cursor := root_corner;
    row_right := root_corner.x + size.x;
    row_top := root_corner.y + size.y;
    thickness: float;

    if horizontal thickness = cast(float) (cast(float64) root_corner.y + cast(float64) size.y * fraction) - root_corner.y;
    else thickness = cast(float) (cast(float64) root_corner.x + cast(float64) size.x * fraction) - root_corner.x;

    for index: unsized_cursor..child_index - 1 {
        node := children[index];
        item := *display.nodes[get_index(display.treemap, node)];
        item.node = node;
        item.corner = cursor;
        share: float64;
        if weight > 0 share = node.size / weight;

        if horizontal {
            item.size.y = thickness;
            next := cast(float) (cast(float64) cursor.x + cast(float64) size.x * share);
            if index == child_index - 1 next = row_right;

            item.size.x = max(cast(float) 0, next - cursor.x);
            cursor.x = next;
        } else {
            item.size.x = thickness;
            next := cast(float) (cast(float64) cursor.y + cast(float64) size.y * share);
            if index == child_index - 1 next = row_top;

            item.size.y = max(cast(float) 0, next - cursor.y);
            cursor.y = next;
        }
    }

    return weight;
}

#scope_file
#import "Basic";
B :: #import "Bucket_Array";
Sorting :: #import "Sort";
Math :: #import "Math";

descending :: (a: *Treemap_Node, b: *Treemap_Node) -> int {
    if a.size > b.size return -1;
    if a.size < b.size return 1;
    return 0;
}

weigh :: (node: *Treemap_Node) -> float64 {
    if node.children.count > 0 {
        node.size = 0;
        for child: node.children node.size += weigh(child);
        Sorting.quick_sort(node.children, descending);
    }

    assert(node.size >= 0 && Math.is_finite(node.size), "Treemap weights must be finite and nonnegative");

    return node.size;
}

prepare_border :: (display: *Treemap_Display, node: *Treemap_Node, proc: (corner: Vector2, outer_dimensions: Vector2, node: *Treemap_Node, parent: *Display_Node, border_values: *[4] float)) {
    item := *display.nodes[get_index(display.treemap, node)];
    for *width: item.border width.* = 0;

    if proc {
        parent: *Display_Node;
        if node.parent parent = *display.nodes[get_index(display.treemap, node.parent)];
        proc(item.corner, item.size, node, parent, *item.border);
    }

    for width: item.border assert(width >= 0);

    fit_borders(*item.border[0], *item.border[2], item.size.x);
    fit_borders(*item.border[1], *item.border[3], item.size.y);
}

// Shrinks two opposite borders, in proportion, to what the rectangle has room for.
fit_borders :: (first: *float, second: *float, room: float) {
    total := first.* + second.*;

    if total <= room return;

    first.* *= max(room, 0) / total;
    second.* = max(room, 0) - first.*;
}

worst_ratio :: (sum: float64, smallest: float64, largest: float64, total: float64, short_side: float64, long_side: float64) -> float64 {
    if smallest <= 0 || short_side <= 0 || long_side <= 0 || total <= 0 return 1.7976931348623157e308;

    share := sum / total;
    side_ratio := short_side / long_side;
    square := share * share;
    lower := side_ratio * (smallest / total);

    if square == 0 || lower == 0 return 1.7976931348623157e308;

    return max(side_ratio * (largest / total) / square, square / lower);
}

layout_children :: (children: [] *Treemap_Node, display: *Treemap_Display, corner: Vector2, size: Vector2, weight: float64) {
    corner := corner;
    size := size;
    start: s64;
    right := corner.x + size.x;
    top := corner.y + size.y;

    while start < children.count {
        end := start + 1;
        sum := children[start].size;
        minimum := sum;
        maximum := sum;
        short_side := cast(float64) min(size.x, size.y);
        long_side := cast(float64) max(size.x, size.y);
        score := worst_ratio(sum, minimum, maximum, weight, short_side, long_side);

        while end < children.count && children[end].size > 0 {
            next := children[end].size;
            next_min := min(minimum, next);
            next_max := max(maximum, next);
            next_score := worst_ratio(sum + next, next_min, next_max, weight, short_side, long_side);

            if next_score > score break;

            sum += next;
            minimum = next_min;
            maximum = next_max;
            score = next_score;
            end += 1;
        }

        horizontal := size.x < size.y;
        flushed := flush_nodes(children, start, end, display, corner, weight, horizontal, size);
        first := display.nodes[get_index(display.treemap, children[start])];

        if horizontal {
            corner.y += first.size.y;
            size.y = max(cast(float) 0, top - corner.y);
        } else {
            corner.x += first.size.x;
            size.x = max(cast(float) 0, right - corner.x);
        }

        weight = max(cast(float64) 0, weight - flushed);
        start = end;
    }
}
