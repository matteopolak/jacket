// Tooltips: text near the pointer after it rests on a node for a moment.
//
// The delay is counted on the UI's clock (`ui.now`), so a test advances the clock instead of
// waiting, and the platform loop wakes at the due time (`next_wake`).

// Seconds the pointer rests on a node before its tooltip appears.
TOOLTIP_DELAY_SECONDS :: 0.5;

// Give a node a tooltip, shown near the pointer after it rests on the node (or on a child of it
// without a tooltip of its own). An empty text removes it.
//
// - node: the widget to describe.
// - text: the tooltip text. It is copied.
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
        label(node.tooltip, .{ size = root_ui(overlay.ui).theme_value.font_size - 1 });
    });

    state.shown = overlay.id;
}
