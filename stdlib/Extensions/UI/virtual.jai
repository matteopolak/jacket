// Lists that build only the rows in view: `virtual_list`.
//
// The list is a scroll container whose rows are made while the window is laid out, not while the
// app is built. Each frame that scrolls, resizes or changes the list works out which rows are in
// view (plus a few more on each side), keeps the rows it has for those keys, disposes the rest and
// builds the missing ones. The cost of a frame follows the number of rows in view, never the
// number of rows in the list. See docs/extensions/ui-reactive.md.

// How a `virtual_list` sizes and builds its rows.
//
// ```jai
// options := Virtual_Options.{ row_height = 22, overscan = 5 };
// assert(options.estimate_height == 0);
// ```
Virtual_Options :: struct {
    row_height: float; // every row is this tall. 0: rows are measured as they are built
    estimate_height: float; // measured rows: the height assumed for rows not built yet. 0: the first row built
    overscan: int = 3; // rows built beyond each edge of the view
    style: Node_Style; // the list's own style. With no `height` and no `grow`, the list grows to fill its parent
}

// A scrolling list of `count(data)` rows that builds only the rows in view. `row(data, item)` runs
// once for each row that comes into view, in a scope of its own that is disposed when the row leaves
// the view, so a row costs nothing while it is far away. Rows keep their nodes while their key
// stays in view, also when the rows around them change.
//
// The list is its own scroll container: give it a size with `grow` or `height` in `options.style`
// (a list with neither fills its parent). Wheel and trackpad scrolling work as for `scroll`.
//
// `count` is tracked. Whatever else should rebuild the visible rows, such as a new sort order, is
// read in `count` too (`get(version)`), as for `each`. A row reads the item's data through signals
// so that it updates alone.
//
// - data: passed to all procedures.
// - count: how many rows there are.
// - key: the key of the row at an index; it names the row while it scrolls away and back, so focus and
//   selection can follow it. Keys must be unique. Leave it out and a row's key is its index.
// - row: builds the row's widgets, as for `each`. `item.index` follows the row's position.
// - options: row height and overscan.
//
// Returns the list's node, for `scroll_to`.
//
// With `row_height`, every row is that tall and the scroll extent is exact. Without it, a row is
// measured when it is built and the rows not built yet count as the first row's height (or
// `estimate_height`), so the extent is an estimate that settles as you scroll. The heights are
// remembered by row index.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// Names :: struct {
//     names: [..] string;
// }
// names: Names;
// defer array_free(names.names);
// for 0..9999 array_add(*names.names, tprint("name %", it));
// mount(*ui, *names, (n: *Names) {
//     virtual_list(n, (n: *Names) -> int {
//         return n.names.count;
//     }, (n: *Names, item: *Each_Item) {
//         list_item(n.names[peek(item.index)]);
//     }, .{ row_height = 22 });
// });
// frame(*ui);
// assert(find_label(*ui, "name 0") != null);
// assert(find_label(*ui, "name 9999") == null); // not built: it is far below the view
// ```
virtual_list :: (data: *$D, count: (*D) -> int, key: (*D, int) -> u64, row: (*D, *Each_Item), options: Virtual_Options = .{}) -> *Node {
    v := scoped_new(Virtual);
    v.data = data;
    v.count = cast((data: *void) -> int) count;
    v.key = cast((data: *void, index: int) -> u64) key;
    v.row = cast((data: *void, item: *Each_Item)) row;
    v.options = options;
    v.estimate = ifx options.estimate_height > 0 then options.estimate_height else FIRST_ESTIMATE;

    style := options.style;
    if style.height <= 0 && style.grow <= 0 style.grow = 1;

    node := begin_container(.VERTICAL, .SCROLL, style);
    node.scrolls = true;
    node.pointer = true;
    make_scrollbars(node);
    node.line_height = options.row_height;
    node.list = v;
    end_container(context.ui);

    v.node = node;
    v.holder = scope();

    ui := context.ui;

    array_add(*ui.virtuals, node);

    erased: *void = v;

    on_cleanup(erased, (data: *void) {
        v := cast(*Virtual) data;

        remove_value(*v.node.ui.virtuals, v.node);
        v.node.list = null;

        for v.rows free(it);

        array_free(v.rows);
        array_free(v.heights);
        array_free(v.tree);
    });

    effect(v, (v: *Virtual) {
        count := v.count(v.data);

        resize_heights(v, count);
        v.stale = true;

        invalidate_measure(v.node);
        mark_arrange(v.node);
    });

    return node;
}

// A `virtual_list` whose rows are named by their index.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     virtual_list(u, (u: *UI_State) -> int {
//         return 1000;
//     }, (u: *UI_State, item: *Each_Item) {
//         label(tprint("row %", item.key));
//     }, .{ row_height = 20 });
// });
// frame(*ui);
// assert(find_label(*ui, "row 0") != null);
// ```
virtual_list :: (data: *$D, count: (*D) -> int, row: (*D, *Each_Item), options: Virtual_Options = .{}) -> *Node {
    return virtual_list(data, count, null, row, options);
}

// Scroll a `virtual_list` just far enough that the row named `key` is in view. Does nothing for a key
// that is not in the list. Looking the key up asks `key` for each row in turn, so call it for a
// command (a search result, a jump) and not every frame.
//
// - list: the node `virtual_list` returned.
// - key: the key of the row to show.
//
// Returns whether the key was found.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// list: *Node;
// mount(*ui, *list, (l: **Node) {
//     l.* = virtual_list(l, (l: **Node) -> int {
//         return 5000;
//     }, (l: **Node, item: *Each_Item) {
//         label(tprint("row %", item.key));
//     }, .{ row_height = 20 });
// });
// frame(*ui);
// assert(scroll_to(list, 4000));
// frame(*ui);
// assert(find_label(*ui, "row 4000") != null);
// ```
scroll_to :: (list: *Node, key: u64) -> bool {
    v := list.list;
    if !v return false;

    for 0..v.rows_total - 1 {
        if key_at(v, it) == key {
            scroll_to_index(list, it);
            return true;
        }
    }

    return false;
}

// Scroll a `virtual_list` just far enough that row `index` is in view.
//
// - list: the node `virtual_list` returned.
// - index: the row's position, from 0.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// list: *Node;
// mount(*ui, *list, (l: **Node) {
//     l.* = virtual_list(l, (l: **Node) -> int {
//         return 5000;
//     }, (l: **Node, item: *Each_Item) {
//         label(tprint("row %", item.key));
//     }, .{ row_height = 20 });
// });
// frame(*ui);
// scroll_to_index(list, 100);
// frame(*ui);
// assert(find_label(*ui, "row 100") != null);
// ```
scroll_to_index :: (list: *Node, index: int) {
    v := list.list;
    if !v || index < 0 || index >= v.rows_total return;

    // Rows not measured yet are only estimated, so the layout asks again once it has measured what this shows.
    v.reveal = index;
    v.revealing = true;
    keep_in_view(v, index);
    mark_arrange(list);
}

#scope_module

// Scroll as little as brings row `index` into view, its top first when it is taller than the view. Returns whether that
// moved the list.
keep_in_view :: (v: *Virtual, index: int) -> bool {
    list := v.node;
    before := list.scroll_y;
    top := offset_of(v, index);
    height := height_of(v, index);
    view := viewport_height(v);

    if top < list.scroll_y || height > view {
        list.scroll_y = cast(float) top;
    } else if top + height > cast(float64) list.scroll_y + view {
        list.scroll_y = cast(float) (top + height - view);
    }

    return list.scroll_y != before; // jailint: allow(float_equality) any change at all moves the list
}

// How many passes of build rows, measure, arrange a layout makes at most. A pass after the first
// only runs when the rows it built moved the window.
MAX_LAYOUT_PASSES :: 6;

// Height assumed for rows before any row has been measured.
FIRST_ESTIMATE :: 20.0;

Virtual_Row :: struct {
    item: Each_Item;
    scope: *Scope;
    node: *Node; // the column that holds the row's widgets
    claimed: bool;
}

Virtual :: struct {
    data: *void;
    count: (data: *void) -> int;
    key: (data: *void, index: int) -> u64;
    row: (data: *void, item: *Each_Item);
    options: Virtual_Options;
    node: *Node;
    holder: *Scope;

    rows: [..] *Virtual_Row; // the rows built, in order of index
    first: int; // the rows built are for the indices `first` to `last - 1`
    last: int;
    stale: bool; // the count or the keys may have changed

    // Measured rows. `heights[i]` is row i's height once it was measured, else 0; `tree` is a
    // Fenwick tree over `heights[i] - estimate` for the measured rows, so the offset of any row
    // and the row at any offset cost a few steps, not a walk over the list. Offsets and their sums
    // are 64-bit: 32-bit floats tell positions apart only to whole points past 16 million.
    rows_total: int; // how many rows the list has now
    heights: [..] float; // only for rows that are measured
    tree: [..] float64;
    estimate: float;
    measured_any: bool; // the first measured row has set `estimate`, unless the options did
    total_delta: float64;

    // The row `scroll_to_index` asked for, until the layout that follows has shown it.
    reveal: int;
    revealing: bool;

    // The row that had the keyboard focus when it left the view, so the row that comes back for the
    // same key gets it again: the key, and which of its focusable nodes it was.
    focus_pending: bool;
    focus_key: u64;
    focus_ordinal: int;
}

fixed_height :: (v: *Virtual) -> bool {
    return v.options.row_height > 0;
}

key_at :: (v: *Virtual, index: int) -> u64 {
    if !v.key return cast(u64) index;
    return v.key(v.data, index);
}

// The height of the inside of the list: what rows are scrolled through.
viewport_height :: (v: *Virtual) -> float {
    node := v.node;
    height := node.rect.h;

    // Before the first layout the list has no rectangle: the window is as good a bound as any.
    if height <= 0 {
        height = ifx node.style.height > 0 then node.style.height else node.ui.size.y;
    }

    return max(height - 2 * (node.style.padding + node.style.padding_y), 0);
}

resize_heights :: (v: *Virtual, count: int) {
    if count == v.rows_total return;

    old := v.rows_total;

    v.rows_total = count;

    // A list of one row height needs nothing per row.
    if fixed_height(v) return;

    array_resize(*v.heights, count);
    for old..count - 1 v.heights[it] = 0;

    rebuild_tree(v);
}

rebuild_tree :: (v: *Virtual) {
    count := v.rows_total;

    array_resize(*v.tree, count + 1);
    v.total_delta = 0;

    for 0..count {
        v.tree[it] = 0;
    }

    for 0..count - 1 {
        if v.heights[it] > 0 add_delta(v, it, v.heights[it] - v.estimate);
    }
}

add_delta :: (v: *Virtual, index: int, delta: float64) {
    v.total_delta += delta;

    i := index + 1;

    while i < v.tree.count {
        v.tree[i] += delta;
        i += i & -i;
    }
}

// The sum of `height - estimate` over the first `count` rows.
delta_before :: (v: *Virtual, count: int) -> float64 {
    sum: float64;
    i := count;

    while i > 0 {
        sum += v.tree[i];
        i -= i & -i;
    }

    return sum;
}

// Where row `index` starts, from the top of the content.
offset_of :: (v: *Virtual, index: int) -> float64 {
    if fixed_height(v) return index * cast(float64) v.options.row_height;
    return index * cast(float64) v.estimate + delta_before(v, index);
}

height_of :: (v: *Virtual, index: int) -> float {
    if fixed_height(v) return v.options.row_height;
    if v.heights[index] > 0 return v.heights[index];
    return v.estimate;
}

// The height of everything the list scrolls through.
extent_of :: (v: *Virtual) -> float64 {
    count := v.rows_total;

    if fixed_height(v) return count * cast(float64) v.options.row_height;
    return count * cast(float64) v.estimate + v.total_delta;
}

// The row that contains `offset`: the last row that starts at or before it.
index_at :: (v: *Virtual, offset: float64) -> int {
    count := v.rows_total;

    if count == 0 || offset <= 0 return 0;

    if fixed_height(v) return min(cast(int) (offset / v.options.row_height), count - 1);

    // Walk down the Fenwick tree to the largest `pos` whose rows end at or before `offset`.
    pos := 0;
    sum: float64;
    step := 1;

    while step * 2 <= count step *= 2;

    while step > 0 {
        next := pos + step;

        if next <= count {
            reach := next * v.estimate + sum + v.tree[next];

            if reach <= offset {
                pos = next;
                sum += v.tree[next];
            }
        }

        step /= 2;
    }

    return min(pos, count - 1);
}

// How many rows start before `offset`: the end of the rows that are in view when the view ends there.
index_after :: (v: *Virtual, offset: float64) -> int {
    index := index_at(v, offset);
    if offset_of(v, index) < offset return index + 1;

    return index;
}

// The scroll offset the list will have after layout clamps it.
clamped_scroll :: (v: *Virtual) -> float {
    return cast(float) clamp(cast(float64) v.node.scroll_y, 0, max(extent_of(v) - viewport_height(v), 0));
}

// Record the heights of the rows that were measured, for the extent and the offsets. A row that
// ends above the view and changes height moves the view with it, so the rows in view stay put.
// Returns the content size.
virtual_content :: (node: *Node) -> Vec2 {
    v := node.list;
    size := Vec2.{ 0, 0 };

    if !fixed_height(v) {
        for v.rows {
            height := it.node.natural.y;

            if !v.measured_any && height > 0 {
                v.measured_any = true;

                if v.options.estimate_height <= 0 {
                    v.estimate = height;
                    rebuild_tree(v);
                }

                node.line_height = v.estimate; // a wheel notch scrolls three of the rows as built
            }

            index := peek(it.item.index);

            if index >= v.rows_total || height <= 0 continue;

            old := v.heights[index];
            // jailint: allow(float_equality): a height that differs at all moves the rows below it
            if old == height continue;

            before := ifx old > 0 then old else v.estimate;

            if offset_of(v, index) + before <= node.scroll_y node.scroll_y += height - before;

            v.heights[index] = height;
            add_delta(v, index, height - before);
        }
    }

    for v.rows size.x = max(size.x, it.node.natural.x);

    size.y = cast(float) extent_of(v);

    return size;
}

// Build the rows that should be built now and dispose the others. Returns whether any list changed
// its rows, which means the layout has to measure and place them.
sync_virtual_lists :: (ui: *UI_State) -> bool {
    changed := false;

    for ui.virtuals {
        if sync_virtual(ui, it) changed = true;
    }

    return changed;
}

sync_virtual :: (ui: *UI_State, node: *Node) -> bool {
    v := node.list;
    count := v.rows_total;

    moved := false;

    if v.revealing && v.reveal < count moved = keep_in_view(v, v.reveal);

    scroll := clamped_scroll(v);

    node.scroll_y = scroll;

    first := 0;
    last := 0;

    if count > 0 {
        view := viewport_height(v);
        first = max(index_at(v, scroll) - v.options.overscan, 0);
        last = min(index_after(v, cast(float64) scroll + view) + v.options.overscan, count);
    }

    if !v.stale && first == v.first && last == v.last return moved;

    v.stale = false;
    v.first = first;
    v.last = last;

    known: Table(u64, *Virtual_Row);
    known.allocator = temp;

    for v.rows table_set(*known, it.item.key, it);

    rows: [..] *Virtual_Row;
    rows.allocator = temp;

    for index: first..last - 1 {
        key := key_at(v, index);
        row: *Virtual_Row;
        found := table_find_pointer(*known, key);

        if found && !found.*.claimed {
            row = found.*;
            set(row.item.index, index);
        } else {
            row = build_virtual_row(v, key, index);
        }

        row.claimed = true;
        array_add(*rows, row);
    }

    for v.rows {
        if it.claimed continue;

        remember_focus(v, it);
        free(it.scope);
        free(it);
    }

    array_reset(*v.rows);

    for rows {
        it.claimed = false;
        array_add(*v.rows, it);
    }

    place_rows(v);

    return true;
}

// Put the rows' nodes under the list in the order of `v.rows`.
place_rows :: (v: *Virtual) {
    children := v.node.children;
    same := children.count == v.rows.count;

    if same {
        for v.rows {
            if children[it_index] != it.node {
                same = false;
                break;
            }
        }
    }

    if same return;

    array_reset_keeping_memory(*v.node.children);
    for v.rows array_add(*v.node.children, it.node);

    touch_structure(v.node);
}

build_virtual_row :: (v: *Virtual, key: u64, index: int) -> *Virtual_Row {
    ui := v.node.ui;
    row := New(Virtual_Row);
    row.item.key = key;

    push_scope(v.holder);
    row.scope = scope();
    pop_scope();

    push_scope(row.scope);
    defer pop_scope();

    row.item.index = signal(index);

    style: Node_Style;

    if fixed_height(v) {
        style.height = v.options.row_height;
        style.clip = true;
    }

    array_add(*ui.stack, v.node);
    row.node = begin_container(.VERTICAL, .GROUP, style);

    outer := context.reactive.current;

    context.reactive.current = null;

    v.row(v.data, *row.item);

    context.reactive.current = outer;

    end_container(ui);
    pop(*ui.stack);

    restore_focus(v, row);

    return row;
}

// When the row that has the keyboard focus is about to be disposed, note which node of it has it.
remember_focus :: (v: *Virtual, row: *Virtual_Row) {
    ui := v.node.ui;
    focus := ui.focus;

    if !focus return;

    node := focus;

    while node && node != row.node node = node.parent;

    if !node return;

    ordinal := 0;
    found := false;

    count_focusable_before(row.node, focus, *ordinal, *found);

    if !found return;

    v.focus_pending = true;
    v.focus_key = row.item.key;
    v.focus_ordinal = ordinal;
}

count_focusable_before :: (node: *Node, target: *Node, ordinal: *int, found: *bool) {
    if found.* return;

    if node == target {
        found.* = true;
        return;
    }

    if node.focusable ordinal.* += 1;

    for node.children {
        count_focusable_before(it, target, ordinal, found);
        if found.* return;
    }
}

nth_focusable :: (node: *Node, ordinal: *int) -> *Node {
    if node.focusable {
        if ordinal.* == 0 return node;
        ordinal.* -= 1;
    }

    for node.children {
        found := nth_focusable(it, ordinal);
        if found return found;
    }

    return null;
}

// A row came into view: if it is the one that had the focus when it left, give the focus back, unless
// the user has put it somewhere else since.
restore_focus :: (v: *Virtual, row: *Virtual_Row) {
    if !v.focus_pending || v.focus_key != row.item.key return;

    v.focus_pending = false;

    ui := v.node.ui;
    if ui.focus return;

    ordinal := v.focus_ordinal;
    target := nth_focusable(row.node, *ordinal);

    if target set_focus(ui, target);
}
