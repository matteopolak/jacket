// Layout: measure bottom up, arrange top down, and only where something changed.
//
// A node is measured when its own size inputs changed (`measure_dirty`) or a child's size did. A
// node places its children again when its own rectangle changed, its children changed size or were
// added or removed, or its style changed. Everything else keeps the rectangle it has.

#scope_module

layout_tree :: (ui: *UI_State) {
    if !ui.layout_pending return;

    root := ui.root;
    window := UI_Rect.{ 0, 0, ui.size.x, ui.size.y };

    // A list that builds its rows as they scroll into view needs the window's size to know which
    // rows, and the rows' sizes to know where the others are: build, measure and arrange until the
    // rows built are the ones the arranged window shows.
    settled := false;

    for 0..MAX_LAYOUT_PASSES - 1 {
        changed := sync_virtual_lists(ui);

        if it > 0 && !changed {
            settled = true;
            break;
        }

        measure(ui, root);
        arrange(ui, root, window, window);

        if ui.overlay_root {
            measure(ui, ui.overlay_root);
            arrange(ui, ui.overlay_root, window, window);
        }
    }

    ui.layout_pending = !settled;

    if settled for ui.virtuals it.list.revealing = false;
}

#scope_file

pad_x :: (style: Node_Style) -> float {
    return 2 * (style.padding + style.padding_x);
}

pad_y :: (style: Node_Style) -> float {
    return 2 * (style.padding + style.padding_y);
}

// The nodes the container lays out: its children, with fragments replaced by theirs.
children_of :: (node: *Node) -> [] *Node {
    if node.layout_children_stale {
        array_reset_keeping_memory(*node.layout_children);
        collect_children(node, *node.layout_children);
        node.layout_children_stale = false;
    }

    return node.layout_children;
}

collect_children :: (node: *Node, into: *[..] *Node) {
    for node.children {
        if it.kind == .FRAGMENT collect_children(it, into);
        else array_add(into, it);
    }
}

// Returns whether the node's natural size changed.
measure :: (ui: *UI_State, node: *Node) -> bool {
    ui.stats.layout_visits += 1;
    if !node.measure_dirty && !node.sub_measure return false;

    children_changed := false;

    // Only the children that wait to be measured, which are the ones with something to do.
    for node.pending_measure {
        it.queued_measure_in = null;
        if measure(ui, it) children_changed = true;
    }

    array_reset_keeping_memory(*node.pending_measure);

    changed := false;

    if node.measure_dirty || children_changed {
        old := node.natural;

        node.natural = natural_size(ui, node);
        // jailint: allow(float_equality): any change to the size, however small, needs a new arrange
        changed = old.x != node.natural.x || old.y != node.natural.y;
        ui.stats.nodes_measured += 1;

        if children_changed mark_arrange(node);
    }

    node.measure_dirty = false;
    node.sub_measure = false;

    return changed;
}

natural_size :: (ui: *UI_State, node: *Node) -> Vec2 {
    style := node.style;
    size := Vec2.{ 0, 0 };

    if node.kind == .TEXT {
        metrics := font_metrics(*ui.text, node.text_style.font, node.text_style.size);

        if node.wrap_width > 0 {
            lines := wrapped_lines(ui, node);

            for lines size.x = max(size.x, shaped_width(*ui.text, it, node.text_style));

            size.x += pad_x(style);
            size.y = metrics.line_height * max(lines.count, 1) + pad_y(style);
        } else {
            size.x = shaped_width(*ui.text, node.text, node.text_style) + pad_x(style);
            size.y = metrics.line_height + pad_y(style);
        }
    } else if node.kind == .LEAF {
        size = node.paint_size;

        if node.measure {
            if !node.measure_watch {
                node.measure_watch = create_watch(node, (node: *Node) {
                    invalidate_measure(node);
                });
            }

            watch_begin(node.measure_watch);
            size = node.measure(ui, node);
            watch_end(node.measure_watch);
        }
    } else if node.kind == .CONTAINER {
        children := children_of(node);
        count := children.count;

        if node.list {
            size = virtual_content(node);
        } else if node.axis == .STACK {
            for children {
                size.x = max(size.x, it.natural.x);
                size.y = max(size.y, it.natural.y);
            }
        } else if node.axis == .HORIZONTAL {
            for children {
                size.x += it.natural.x;
                size.y = max(size.y, it.natural.y);
            }

            if count > 1 size.x += style.gap * (count - 1);
        } else {
            for children {
                size.y += it.natural.y;
                size.x = max(size.x, it.natural.x);
            }

            if count > 1 size.y += style.gap * (count - 1);
        }

        // A proportional split asks for no more than its divider along its axis: its panes take whatever room it is given.
        if node.split_ratio > 0 && count == 3 {
            if node.axis == .HORIZONTAL size.x = children[1].natural.x;
            else size.y = children[1].natural.y;
        }

        node.content = size;

        if node.scrolls {
            if node.axis == .HORIZONTAL size.x = 0;
            else size.y = 0;
        }

        size.x += pad_x(style);
        size.y += pad_y(style);
    }

    if style.width > 0 size.x = style.width;
    if style.height > 0 size.y = style.height;

    size.x = max(size.x, style.min_width);
    size.y = max(size.y, style.min_height);

    return size;
}

main_size :: (axis: Layout_Axis, v: Vec2) -> float {
    if axis == .HORIZONTAL return v.x;
    return v.y;
}

cross_size :: (axis: Layout_Axis, v: Vec2) -> float {
    if axis == .HORIZONTAL return v.y;
    return v.x;
}

// Give `node` its rectangle. Does nothing when the rectangle and the clip are the ones it has and
// nothing below it changed.
arrange :: (ui: *UI_State, node: *Node, rect: UI_Rect, clip: UI_Rect) {
    ui.stats.layout_visits += 1;
    visible := intersect(rect, clip);
    moved := !same_rect(rect, node.rect) || !same_rect(visible, node.clip);

    if !moved && !node.arrange_dirty && !node.sub_arrange return;

    node.rect = rect;
    node.clip = visible;

    if moved || node.arrange_dirty invalidate_paint(node);

    if moved || node.arrange_dirty {
        ui.stats.nodes_arranged += 1;
        #if DEBUG_WARNINGS warn_zero_size(ui, node);
        arrange_children(ui, node);
    } else {
        // Only a descendant needs placing: visit the children that say so.
        child_clip := child_clip_of(node);

        for node.pending_arrange {
            it.queued_arrange_in = null;
            if it.arrange_dirty || it.sub_arrange arrange(ui, it, it.rect, child_clip);
        }
    }

    // Placing every child already visited them all.
    for node.pending_arrange it.queued_arrange_in = null;

    array_reset_keeping_memory(*node.pending_arrange);

    node.arrange_dirty = false;
    node.sub_arrange = false;
}

child_clip_of :: (node: *Node) -> UI_Rect {
    if node.style.clip || node.scrolls return intersect(node.rect, node.clip);
    return node.clip;
}

warn_zero_size :: (ui: *UI_State, node: *Node) {
    if !node.focusable || node.warned_zero_size return;
    // A minimized window has no room for anything, which says nothing about the layout.
    if ui.size.x <= 0 || ui.size.y <= 0 return;
    if node.rect.w > 0 && node.rect.h > 0 return;

    node.warned_zero_size = true;

    name := tprint("%", node.role);
    if node.label.count name = tprint("% \"%\"", name, node.label);

    message := tprint("UI: the focusable % has a zero-size rect (% x %), so it cannot be seen, clicked or focused; give the column or row around it `grow`, or the widget a size\n", name, node.rect.w, node.rect.h);

    context.logger(message, context.logger_data, Log_Info.{ common_flags = .WARNING });
}

arrange_children :: (ui: *UI_State, node: *Node) {
    style := node.style;
    children := children_of(node);
    count := children.count;

    if !count return;

    pad_left := style.padding + style.padding_x;
    pad_top := style.padding + style.padding_y;
    inner := UI_Rect.{ node.rect.x + pad_left, node.rect.y + pad_top, max(node.rect.w - pad_x(style), 0), max(node.rect.h - pad_y(style), 0) };

    child_clip := child_clip_of(node);

    if node.axis == .STACK {
        for child: children {
            rect := inner;
            if child.placement != .NONE rect = placed_rect(ui, child);
            else if style.align != .STRETCH rect = aligned_in(inner, child.natural, style.align, style.align);
            arrange(ui, child, rect, child_clip);
        }

        return;
    }

    horizontal := node.axis == .HORIZONTAL;

    if node.split_ratio > 0 && count == 3 {
        arrange_proportional(ui, node, inner, children, child_clip);
        return;
    }

    space := inner;
    scroll_offset := 0.0;

    if node.scrolls {
        content := node.content;

        if horizontal {
            max_scroll := max(content.x - inner.w, 0);

            node.scroll_x = clamp(node.scroll_x, 0, max_scroll);
            scroll_offset = node.scroll_x;
            space.w = max(content.x, inner.w);
            space.x -= scroll_offset;
        } else {
            max_scroll := max(content.y - inner.h, 0);

            node.scroll_y = clamp(node.scroll_y, 0, max_scroll);
            scroll_offset = node.scroll_y;
            space.h = max(content.y, inner.h);
            space.y -= scroll_offset;
        }
    }

    if node.list {
        arrange_virtual(ui, node, inner, space, child_clip);
        return;
    }

    main_extent := ifx horizontal then space.w else space.h;
    total_natural := 0.0;
    total_grow := 0.0;

    for it, it_index: children {
        total_natural += main_of(node, it, it_index, main_extent);
        total_grow += it.style.grow;
    }

    gap := style.gap;
    cross_extent := ifx horizontal then space.h else space.w;
    free := main_extent - total_natural - gap * (count - 1);

    offset := 0.0;
    extra_gap := 0.0;

    if free > 0 && total_grow == 0 {
        if style.justify == .CENTER offset = free / 2;
        else if style.justify == .END offset = free;
        else if style.justify == .SPACE_BETWEEN && count > 1 extra_gap = free / (count - 1);
    }

    position := ifx horizontal then space.x + offset else space.y + offset;

    for child, child_index: children {
        main := main_of(node, child, child_index, main_extent);

        if free > 0 && total_grow > 0 && child.style.grow > 0 {
            main += free * child.style.grow / total_grow;
        }

        if free < 0 && child.style.grow > 0 && total_grow > 0 {
            minimum := ifx horizontal then child.style.min_width else child.style.min_height;
            main = max(main + free * child.style.grow / total_grow, minimum);
        }

        cross_natural := cross_size(node.axis, child.natural);
        fixed_cross := ifx horizontal then child.style.height > 0 else child.style.width > 0;
        cross := cross_natural;

        if style.align == .STRETCH && !fixed_cross cross = cross_extent;

        cross_start := ifx horizontal then space.y else space.x;

        if style.align == .CENTER cross_start += (cross_extent - cross) / 2;
        else if style.align == .END cross_start += cross_extent - cross;

        rect: UI_Rect;

        if horizontal {
            rect = .{ position, cross_start, main, cross };
        } else {
            rect = .{ cross_start, position, cross, main };
        }

        arrange(ui, child, rect, child_clip);
        position += main + gap + extra_gap;
    }
}

// Place the first pane, the divider and the second pane of a proportional split: the panes share what the divider leaves
// in the proportion `split_ratio`, whatever size their content asks for.
arrange_proportional :: (ui: *UI_State, node: *Node, inner: UI_Rect, children: [] *Node, clip: UI_Rect) {
    horizontal := node.axis == .HORIZONTAL;
    bar := main_size(node.axis, children[1].natural);
    extent := ifx horizontal then inner.w else inner.h;
    first := floor(max(extent - bar, 0) * clamp(node.split_ratio, 0, 1) + 0.5);
    second := max(extent - bar - first, 0);
    sizes := float.[first, bar, second];
    position := ifx horizontal then inner.x else inner.y;

    for child, index: children {
        rect := ifx horizontal then UI_Rect.{ position, inner.y, sizes[index], inner.h } else UI_Rect.{ inner.x, position, inner.w, sizes[index] };

        arrange(ui, child, rect, clip);
        position += sizes[index];
    }
}

// Place the rows built. `space` is the rectangle of the content; a row's place in the view is worked out from `inner`
// in 64 bits, since the offsets of a long list and the scroll are far larger than the difference between them.
arrange_virtual :: (ui: *UI_State, node: *Node, inner: UI_Rect, space: UI_Rect, clip: UI_Rect) {
    v := node.list;
    top := cast(float64) inner.y - node.scroll_y;

    for v.rows {
        y := cast(float) (top + offset_of(v, peek(it.item.index)));
        rect := UI_Rect.{ space.x, y, space.w, it.node.natural.y };
        arrange(ui, it.node, rect, clip);
    }
}

// The size `child` takes along `node`'s axis before spare space is shared. The fixed pane of a
// split keeps the size it was given until the split is too small to leave the other pane its
// minimum, then gives up the same share of its spare size as the fixed panes around it.
main_of :: (node: *Node, child: *Node, index: int, extent: float) -> float {
    size := main_size(node.axis, child.natural);

    if node.role == .SPLIT && index == ifx node.split_second_fixed then 2 else 0 return fixed_pane_size(node, size, extent, root_ui(node.ui).theme_value.divider_size);

    return size;
}

aligned_in :: (outer: UI_Rect, size: Vec2, horizontal: Layout_Align, vertical: Layout_Align) -> UI_Rect {
    rect := UI_Rect.{ outer.x, outer.y, size.x, size.y };

    if horizontal == .CENTER rect.x += (outer.w - size.x) / 2;
    else if horizontal == .END rect.x += outer.w - size.x;
    else if horizontal == .STRETCH rect.w = outer.w;

    if vertical == .CENTER rect.y += (outer.h - size.y) / 2;
    else if vertical == .END rect.y += outer.h - size.y;
    else if vertical == .STRETCH rect.h = outer.h;

    return rect;
}
