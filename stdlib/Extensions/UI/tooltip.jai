// Tooltips: text near the pointer after it rests on a node for a moment.
//
// The delay is counted on the UI's clock (`ui.now`), so a test advances the clock instead of
// waiting, and the platform loop wakes at the due time (`next_wake`).

// Seconds the pointer rests on a node before its tooltip appears.
TOOLTIP_DELAY_SECONDS :: 0.5;

// The widest a tooltip grows, in points, before its text wraps onto another line.
TOOLTIP_MAX_WIDTH :: 280.0;

// Give a node a tooltip, shown near the pointer after it rests on the node (or on a child of it
// without a tooltip of its own). An empty text removes it.
//
// - node: the widget to describe.
// - text: the tooltip text. It is copied. A newline starts a new line, and a line wider than
//   `TOOLTIP_MAX_WIDTH` wraps at spaces.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     tooltip(button("Play"), "Start the game");
// });
// frame(*ui);
// assert(find_label(*ui, "Play").tooltip == "Start the game");
// ```
tooltip :: (node: *Node, text: string) -> *Node {
    replace_string(node, *node.tooltip, text);
    return node;
}

// The tooltip that is pending or shown. Internal.
Tooltip_State :: struct {
    node: *Node; // the node whose tooltip is pending or shown
    due: float64; // when it appears; 0 when none is pending
    shown: u64; // the overlay showing it; 0 when none
}

#scope_module

tooltip_due :: (ui: *UI_State) -> float64 {
    return ui.tooltip.due;
}

// The pointer moved onto `node` (or off every node): restart the delay for its tooltip.
tooltip_hover :: (ui: *UI_State, node: *Node) {
    hide_tooltip(ui);

    owner := node;
    while owner && !owner.tooltip.count owner = owner.parent;

    ui.tooltip.node = owner;
    ui.tooltip.due = ifx owner then ui.now + TOOLTIP_DELAY_SECONDS else 0.0;
}

hide_tooltip :: (ui: *UI_State) {
    ui.tooltip.due = 0;

    if ui.tooltip.shown {
        overlay := find_overlay(ui, ui.tooltip.shown);
        if overlay close_overlay(overlay);
        ui.tooltip.shown = 0;
    }
}

// Show the tooltip when its delay has passed.
update_tooltip :: (ui: *UI_State) {
    state := *ui.tooltip;

    if !state.node || state.due <= 0 || ui.now < state.due return;

    state.due = 0;

    t := root_ui(ui).theme_value;
    options: Popup_Options;
    options.placement = .BELOW;
    options.dismiss_outside = false;
    options.style = .{ padding = 4, padding_x = 4, background = t.surface_overlay, border = t.border_width, border_color = t.outline_strong, radius = t.radius, shadow = .{ color = t.shadow, blur = 12, offset_y = 4 } };

    anchor := UI_Rect.{ ui.input.mouse_x + 8, ui.input.mouse_y, 1, 20 };

    overlay := open_overlay(ui, anchor, .TOOLTIP, .TOOLTIP, options, state.node, (data: *void, overlay: *Overlay) {
        node := cast(*Node) data;
        options := Text_Options.{ size = root_ui(overlay.ui).theme_value.font_size - 1, no_elide = true };
        lines := tooltip_lines(overlay.ui, node.tooltip, resolve_text(options), TOOLTIP_MAX_WIDTH);

        for column() {
            for line: lines label(line, options);
        }
    });

    state.shown = overlay.id;
}

// The lines of a TEXT node with `wrap_width`: its text cut to fit that width less its horizontal padding.
// Temporary storage.
wrapped_lines :: (ui: *UI_State, node: *Node) -> [] string {
    inset := 2 * node.style.padding + 2 * node.style.padding_x;

    return tooltip_lines(ui, node.text, node.text_style, max(node.wrap_width - inset, 1));
}

// `text` cut into the lines a tooltip shows: at each newline, and at the last space that keeps a
// line within `max_width`. A word wider than that stays on one line. The lines point into `text`,
// and the array is in temporary storage.
tooltip_lines :: (ui: *UI_State, text: string, style: Text_Style, max_width: float) -> [] string {
    lines: [..] string;
    lines.allocator = temp;

    start := 0;

    while start < text.count {
        end := start;
        while end < text.count && text[end] != #char "\n" end += 1;

        if end == start array_add(*lines, "");

        from := start;

        while from < end {
            stop := end;

            if shaped_width(*ui.text, string.{ end - from, text.data + from }, style) > max_width {
                first := -1;
                best := -1;

                for i: from + 1..end - 1 {
                    if text[i] != #char " " continue;

                    if first < 0 first = i;
                    if shaped_width(*ui.text, string.{ i - from, text.data + from }, style) > max_width break;

                    best = i;
                }

                if best >= 0 {
                    stop = best;
                } else if first >= 0 {
                    stop = first;
                }
            }

            array_add(*lines, string.{ stop - from, text.data + from });

            from = stop;
            while from < end && text[from] == #char " " from += 1;
        }

        start = end + 1;
    }

    return lines;
}
