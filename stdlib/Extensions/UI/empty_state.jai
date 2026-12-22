// What a pane shows when it has nothing to show: a short title and the actions that fill it.
//
// The block is left aligned as a group and sits in the middle of the pane. Each action is a
// row with an icon, its name and its shortcut at the right. Rows are clickable, take the keyboard
// (Up and Down move, Home and End jump, Enter and Space run) and light up under the pointer. A
// pane with nothing to offer uses `empty_note`.

// One row of an empty state.
//
// ```jai
// action := Empty_Action.{ label = "Open File…", icon = .FILE, shortcut = "Ctrl+O" };
// assert(action.icon == .FILE);
// ```
Empty_Action :: struct {
    label: string;
    icon: Icon;
    shortcut: string; // shown muted at the right; it is only text, the app handles the keys
    on_select: Handler; // runs when the row is clicked, or Enter or Space press it while focused
}

// Options for `empty_state`.
//
// ```jai
// options := Empty_State_Options.{ icon = .FOLDER, focus = true };
// assert(options.focus);
// ```
Empty_State_Options :: struct {
    icon: Icon; // a small icon before the title
    focus: bool; // when nothing has the keyboard, give it to the first row so the arrow keys and Enter work at once
}

// The title and rows of a pane with nothing in it, centred in the space it is given.
//
// - title: the line above the rows, such as "No file open". It is copied.
// - actions: the rows, top to bottom. Their text is copied; the handlers' data must outlive the node.
// - options: the title's icon and the initial focus.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// opened := 0;
// mount(*ui, *opened, (n: *int) {
//     actions: [2] Empty_Action = .[
//         .{ label = "Open File…", icon = .FILE, shortcut = "Ctrl+O", on_select = handler(n, (n: *int) {
//             n.* += 1;
//         }) },
//         .{ label = "Open Folder…", icon = .FOLDER }
//     ];
//     empty_state("No file open", actions, .{ icon = .FILE });
// });
// frame(*ui);
// click(*ui, find_label(*ui, "Open File…"));
// frame(*ui);
// assert(opened == 1);
// ```
empty_state :: (title: string, actions: [] Empty_Action, options: Empty_State_Options = .{}) -> *Node {
    t := theme();

    outer := begin_container(.VERTICAL, .GROUP, .{ grow = 1, align = .STRETCH, justify = .CENTER });

    defer end_container(context.ui);

    // Centred along a row, so that in a narrow pane the content starts at its left edge.
    begin_container(.HORIZONTAL, .GROUP, .{ justify = .CENTER });
    defer end_container(context.ui);

    begin_container(.VERTICAL, .GROUP, .{ gap = t.gap * 3, align = .START });
    defer end_container(context.ui);

    // A ghost placeholder: the title and icons rest in the muted colour and only a row under the
    // pointer or with the keyboard comes forward.
    begin_container(.HORIZONTAL, .GROUP, .{ gap = t.gap, padding_x = t.padding, align = .CENTER });
    if options.icon != .NONE icon(options.icon, .{ size = t.control_size - 1, muted = true });

    label(title, .{ muted = true });
    end_container(context.ui);

    state := scoped_new(Empty_State);

    on_cleanup(state, (state: *Empty_State) {
        array_free(state.rows);
    });

    begin_container(.VERTICAL, .GROUP, .{ gap = 1, min_width = 280 });

    for actions {
        row := begin_container(.HORIZONTAL, .LIST_ITEM, .{ align = .CENTER });
        row.pointer = true;
        row.focusable = true;
        row.animated = true;
        row.on_click = it.on_select;
        set_label(row, it.label);

        ref := scoped_new(Empty_Row);
        ref.state = state;
        ref.index = it_index;
        ref.on_select = it.on_select;
        row.on_input = .{ empty_row_input, ref };

        look := scoped_new(List_Item_Look);
        look.container = true;
        bind(row, look, list_item_look);

        if it.icon != .NONE icon(it.icon, .{ size = t.control_size - 1, muted = true });
        else widget(.LEAF, .GROUP, .{ width = t.control_size - 1, height = 1 });

        label(it.label, .{ grow = 1, muted = true });
        if it.shortcut.count shortcut_chip(it.shortcut, true);

        bind(row, row, empty_row_look);

        end_container(context.ui);
        array_add(*state.rows, row);
    }

    end_container(context.ui);

    if options.focus && !context.ui.focus && state.rows.count set_focus(context.ui, state.rows[0]);

    return outer;
}

// One plain line for a pane that has nothing to offer, such as "No messages".
//
// - text: the line. It is copied.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     empty_note("No messages");
// });
// frame(*ui);
// assert(find_label(*ui, "No messages") != null);
// ```
empty_note :: (text: string) -> *Node {
    return label(text, .{ muted = true, padding = theme().padding });
}

#scope_module

Empty_State :: struct {
    rows: [..] *Node;
}

Empty_Row :: struct {
    state: *Empty_State;
    index: int;
    on_select: Handler;
}

// A row rests muted and comes forward to the text colour under the pointer or with the keyboard.
empty_row_look :: (row: *Node, node: *Node) {
    t := theme();
    interaction := interaction_of(node);
    lift := max(interaction.hover_t, ifx interaction.focus_visible then interaction.focus_t else 0.0);

    rest := with_alpha(t.text_muted, 0.85);
    color := mix_color(rest, t.text, lift);

    if node.children.count < 2 return;

    icon_node := node.children[0];

    if icon_node.paint_data {
        data := cast(*Icon_Data) icon_node.paint_data;

        data.options.muted = false;
        data.options.color = color;
        invalidate_paint(icon_node);
    }

    caption := node.children[1];
    style := caption.text_style;

    style.color = color;
    set_text_style(caption, style);
}

empty_row_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    row := cast(*Empty_Row) data;

    if event.kind != .KEY return;

    rows := row.state.rows;
    target := row.index;

    if event.key == {
        case .ARROW_DOWN; target = (row.index + 1) % rows.count;
        case .ARROW_UP; target = (row.index + rows.count - 1) % rows.count;
        case .HOME; target = 0;
        case .END; target = rows.count - 1;
        case .ENTER; #through;
        case .SPACEBAR;
            if !event.repeat && row.on_select.proc row.on_select.proc(row.on_select.data);

            return;
        case; return;
    }

    set_focus(ui, rows[target]);
}
