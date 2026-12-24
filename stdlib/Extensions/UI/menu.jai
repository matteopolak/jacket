// Menus, context menus, the menu bar and the drop-down list, all built on popups.
//
// A menu is a column of items: a label, an optional icon, check mark and shortcut text, and a
// handler. An item with a submenu opens it beside the item while the pointer rests on the item.
// Arrow keys move through the items, Enter picks, Right opens a submenu and Left closes one,
// Escape closes the newest menu. The menu copies its items when it opens.

// One entry of a menu.
//
// ```jai
// item := Menu_Entry.{ label = "Open", shortcut = "Ctrl+O" };
// assert(item.enabled && !item.checked);
// ```
Menu_Entry :: struct {
    label: string;
    shortcut: string; // shown right-aligned and muted; it is only text, the app handles the keys
    icon: Icon;
    enabled: bool = true;
    checked: bool; // a check mark takes the icon's place
    separator: bool; // a rule: every other field is ignored
    on_select: Handler; // runs, after the menu closes, when the item is picked
    submenu: [] Menu_Entry; // opens beside the item on hover; `on_select` is then unused
}

// A rule between groups of items: `.[ item, menu_separator(), other ]`.
//
// ```jai
// assert(menu_separator().separator);
// ```
menu_separator :: () -> Menu_Entry {
    return .{ separator = true };
}

// Options for `open_menu` and `context_menu`.
//
// ```jai
// options := Menu_Options.{ min_width = 160 };
// assert(options.active == 0 - 1 || options.active == 0);
// ```
Menu_Options :: struct {
    placement: Popup_Placement = .BELOW;
    min_width: float;
    on_close: Handler; // runs once when the menu closes, whether or not an item was picked
    keyboard: bool; // start with an item highlighted, as when opened from the keyboard
    active: int; // with `keyboard`: the item to highlight (0: the first one that can be picked)
}

// Open a menu against a rectangle, below it unless `options.placement` says otherwise.
//
// - ui: the UI to open it in.
// - items: the entries. They are copied; the handlers' data must outlive the menu.
// - anchor: the rectangle the menu hangs from, in points (a button's `rect`).
// - options: placement, width and the close handler.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// frame(*ui);
// items: [2] Menu_Entry = .[.{ label = "Open" }, .{ label = "Quit" }];
// menu := open_menu(*ui, items, .{ 10, 10, 40, 20 });
// frame(*ui);
// assert(find_role(*ui, .MENU_ITEM) != null);
// close_popup(menu);
// ```
open_menu :: (ui: *UI_State, items: [] Menu_Entry, anchor: UI_Rect, options: Menu_Options = .{}) -> Popup {
    request: Menu_Request;
    request.items = items;
    request.options = options;

    overlay := open_menu_overlay(ui, anchor, *request, 0, options.placement);

    return .{ ui, overlay.id };
}

// Open a menu with its top left at the pointer, which is how a right click shows one.
//
// - ui: the UI to open it in.
// - items: the entries, as for `open_menu`.
// - options: width and the close handler. Placement is always at the pointer.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// frame(*ui);
// send_mouse_move(*ui, 40, 50);
// frame(*ui);
// items: [1] Menu_Entry = .[.{ label = "Delete" }];
// menu := context_menu(*ui, items);
// frame(*ui);
// assert(popup_node(menu).rect.x == 40 && popup_node(menu).rect.y == 50);
// ```
context_menu :: (ui: *UI_State, items: [] Menu_Entry, options: Menu_Options = .{}) -> Popup {
    anchor := UI_Rect.{ ui.input.mouse_x, ui.input.mouse_y, 0, 0 };
    opened := options;
    opened.placement = .AT_POINT;

    return open_menu(ui, items, anchor, opened);
}

// One menu of a menu bar: a title and its items, fixed or filled in each time the menu opens.
//
// ```jai
// menu := Menu_Bar_Menu.{ label = "File" };
// assert(menu.fill == null);
// ```
Menu_Bar_Menu :: struct {
    label: string;
    items: [] Menu_Entry; // the entries, when they never change
    fill: (data: *void, items: *[..] Menu_Entry); // or: add the entries, run each time the menu opens, so checks and enables are current
    data: *void; // passed to `fill`
}

// A row of menu titles along the top of a window. Clicking a title opens its menu; while one is
// open, moving over another title switches to it, and Left and Right do the same.
//
// - menus: the titles and their items. They are copied.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     file: [1] Menu_Entry = .[.{ label = "New" }];
//     menus: [1] Menu_Bar_Menu = .[.{ label = "File", items = file }];
//     menu_bar(menus);
// });
// frame(*ui);
// click(*ui, find_label(*ui, "File"));
// frame(*ui);
// frame(*ui);
// assert(find_label(*ui, "New") != null);
// ```
menu_bar :: (menus: [] Menu_Bar_Menu) -> *Node {
    t := theme();
    style := Node_Style.{ padding_x = 4, padding_y = 2, gap = 2, align = .CENTER };
    node := begin_container(.HORIZONTAL, .MENU_BAR, style);

    defer end_container(context.ui);

    bar := scoped_new(Menu_Bar_State);
    bar.ui = context.ui;
    bar.node = node;
    bar.open_index = signal(-1);

    for menu: menus {
        copy := menu;
        copy.label = copy_string(menu.label);
        copy.items = copy_items(menu.items);
        array_add(*bar.menus, copy);
    }

    on_cleanup(bar, (bar: *Menu_Bar_State) {
        abandon_menu(bar.open);

        for bar.menus {
            free(it.label.data);
            free_items(it.items);
        }

        array_free(bar.menus);
        array_free(bar.headers);
    });

    for bar.menus {
        header_style := Node_Style.{ padding_x = t.padding, padding_y = t.item_padding + 1, radius = t.radius_small, align = .CENTER };
        header := begin_container(.HORIZONTAL, .MENU_ITEM, header_style);
        header.pointer = true;
        header.animated = true;
        header.wants_hover = true;
        set_label(header, it.label);

        ref := scoped_new(Bar_Header);
        ref.bar = bar;
        ref.index = it_index;
        header.on_input = .{ bar_header_input, ref };
        // A click opens the title's menu, or closes it when it is the one open. A menu the pointer
        // just switched to stays open: the click that follows the move only confirms it.
        header.on_click = handler(ref, (ref: *Bar_Header) {
            bar := ref.bar;

            if peek(bar.open_index) != ref.index bar_open(bar, ref.index, false);
            else if bar.hover_opened bar.hover_opened = false;
            else close_popup(bar.open);
        });
        bind(header, ref, (ref: *Bar_Header, header: *Node) {
            open := get(ref.bar.open_index) == ref.index;
            s := header.style;
            s.background = ifx open then theme().surface_hover else with_alpha(theme().surface_hover, interaction_of(header).hover_t);
            set_style(header, s);
        });

        label(it.label);
        end_container(context.ui);
        array_add(*bar.headers, header);
    }

    return node;
}

// Open the menu of a menu bar by index, as a click on its title does.
//
// - bar: the node `menu_bar` returned.
// - index: which menu, from 0.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     file: [1] Menu_Entry = .[.{ label = "New" }];
//     menus: [1] Menu_Bar_Menu = .[.{ label = "File", items = file }];
//     menu_bar(menus);
// });
// frame(*ui);
// open_menu_bar_menu(find_role(*ui, .MENU_BAR), 0);
// frame(*ui);
// assert(find_label(*ui, "New") != null);
// ```
open_menu_bar_menu :: (bar: *Node, index: int) {
    state := bar_state_of(bar);
    if state bar_open(state, index, true);
}

// Options for `dropdown`.
//
// ```jai
// options := Dropdown_Options.{ width = 160 };
// assert(options.width == 160);
// ```
Dropdown_Options :: struct {
    width: float; // 0: as wide as the widest choice
    on_change: Handler; // runs after the user picks a choice
}

// A drop-down list: shows the chosen string and opens a menu of the choices below it.
//
// - choices: the strings to choose from. They are copied.
// - selected: the index of the chosen one; the widget shows it and sets it when the user picks.
// - options: width and the change handler.
//
// ```jai
// ui := headless(.{ width = 300, height = 200 });
// defer free(*ui);
// Form :: struct {
//     index: *Signal(int);
// }
// form: Form;
// mount(*ui, *form, (f: *Form) {
//     f.index = signal(0);
//     choices: [3] string = .["Low", "Medium", "High"];
//     dropdown(choices, f.index);
// });
// frame(*ui);
// click(*ui, find_role(*ui, .COMBO_BOX));
// frame(*ui);
// frame(*ui);
// click(*ui, find_label(*ui, "High"));
// frame(*ui);
// assert(peek(form.index) == 2);
// ```
dropdown :: (choices: [] string, selected: *Signal(int), options: Dropdown_Options = .{}) -> *Node {
    // The layout is set once, so a caller may change it with `set_style`; the binding below sets only the look.
    t := theme();
    style := Node_Style.{ padding_x = t.padding, gap = t.gap, align = .CENTER, width = options.width, height = input_height(context.ui) };
    node := begin_container(.HORIZONTAL, .COMBO_BOX, style);

    defer end_container(context.ui);

    node.focusable = true;
    node.animated = true;
    node.pointer = true;

    state := scoped_new(Dropdown_State);
    state.node = node;
    state.selected = selected;
    state.on_change = options.on_change;

    for choices array_add(*state.choices, copy_string(it));

    on_cleanup(state, (state: *Dropdown_State) {
        abandon_menu(state.popup);

        for state.choices free(it.data);
        array_free(state.choices);
        array_free(state.picks);
    });

    for choices array_add(*state.picks, .{ state, it_index });

    node.on_click = handler(state, (state: *Dropdown_State) {
        dropdown_toggle(state, false);
    });
    node.on_input = .{ dropdown_input, state };

    bind(node, state, (state: *Dropdown_State, node: *Node) {
        set_style(node, with_look(node.style, input_appearance(node)));
        set_value(node, dropdown_text(state));
    });

    caption := label(state, (state: *Dropdown_State) -> string {
        return dropdown_text(state);
    }, .{ grow = 1 });

    if options.width <= 0 {
        // As wide as the widest choice.
        widest := 0.0;
        text_style := resolve_text(.{});

        for choices widest = max(widest, shaped_width(*context.ui.text, it, text_style));

        s := caption.style;
        s.min_width = widest;
        set_style(caption, s);
    }

    icon(.CHEVRON_DOWN, .{ size = 12, muted = true });

    return node;
}

#scope_module

MENU_PADDING :: 5.0; // between a menu's edge and its items

Menu_Request :: struct {
    items: [] Menu_Entry;
    options: Menu_Options;
    bar: *Menu_Bar_State;
}

Menu_State :: struct {
    ui: *UI_State;
    overlay: u64;
    items: [] Menu_Entry;
    rows: [..] *Node; // one per item; null for a separator
    active: *Signal(int); // the highlighted item, or -1
    child: u64; // the open submenu's overlay, or 0
    child_index: int;
    bar: *Menu_Bar_State; // the menu bar this menu hangs from, if any
}

Menu_Row :: struct {
    state: *Menu_State;
    index: int;
}

Menu_Bar_State :: struct {
    ui: *UI_State;
    node: *Node;
    menus: [..] Menu_Bar_Menu;
    headers: [..] *Node;
    open: Popup;
    open_index: *Signal(int);
    hover_opened: bool; // the open menu came from the pointer moving onto its title, not a click
}

Bar_Header :: struct {
    bar: *Menu_Bar_State;
    index: int;
}

Dropdown_State :: struct {
    node: *Node;
    selected: *Signal(int);
    choices: [..] string;
    picks: [..] Dropdown_Pick;
    on_change: Handler;
    popup: Popup;
}

Dropdown_Pick :: struct {
    state: *Dropdown_State;
    index: int;
}

copy_items :: (items: [] Menu_Entry) -> [] Menu_Entry {
    copies: [..] Menu_Entry;

    for items {
        copy := it;
        copy.label = copy_string(it.label);
        copy.shortcut = copy_string(it.shortcut);
        copy.submenu = copy_items(it.submenu);
        array_add(*copies, copy);
    }

    return copies;
}

free_items :: (items: [] Menu_Entry) {
    for items {
        free(it.label.data);
        free(it.shortcut.data);
        free_items(it.submenu);
    }

    free(items.data);
}

open_menu_overlay :: (ui: *UI_State, anchor: UI_Rect, request: *Menu_Request, parent: u64, placement: Popup_Placement) -> *Overlay {
    options: Popup_Options;
    options.placement = placement;
    options.captures_keys = true;
    options.on_close = request.options.on_close;
    options.style = .{ padding = MENU_PADDING, min_width = request.options.min_width };

    return open_overlay(ui, anchor, .MENU, .MENU, options, request, build_menu, parent);
}

build_menu :: (data: *void, overlay: *Overlay) {
    request := cast(*Menu_Request) data;
    t := theme();

    state := scoped_new(Menu_State);
    state.ui = overlay.ui;
    state.overlay = overlay.id;
    state.items = copy_items(request.items);
    state.active = signal(-1);
    state.bar = request.bar;
    overlay.keys = .{ menu_key, state };

    on_cleanup(state, (state: *Menu_State) {
        free_items(state.items);
        array_free(state.rows);
    });

    for state.items {
        if it.separator {
            begin_container(.VERTICAL, .GROUP, .{ padding_y = 3 });
            separator();
            end_container(context.ui);
            array_add(*state.rows, null);
            continue;
        }

        row_style := Node_Style.{ padding_x = 8, padding_y = t.item_padding + 2, gap = t.gap * 1.5, align = .CENTER, radius = t.radius_small };
        row := begin_container(.HORIZONTAL, .MENU_ITEM, row_style);
        row.pointer = true;
        row.wants_hover = true;
        row.disabled = !it.enabled;
        set_label(row, it.label);

        ref := scoped_new(Menu_Row);
        ref.state = state;
        ref.index = it_index;
        row.on_input = .{ menu_row_input, ref };
        row.on_click = handler(ref, (ref: *Menu_Row) {
            menu_select(ref.state, ref.index, false);
        });

        bind(row, ref, (ref: *Menu_Row, row: *Node) {
            item := ref.state.items[ref.index];
            active := get(ref.state.active) == ref.index && item.enabled;
            s := row.style;
            s.background = ifx active then theme().accent_soft else Color.{};
            set_style(row, s);
            set_value(row, ifx item.checked then "checked" else "");
        });

        slot := widget(.LEAF, .ICON, .{});
        slot.paint_data = ref;
        slot.measure = (ui: *UI_State, slot: *Node) -> Vec2 {
            return .{ 16, 16 };
        };

        slot.paint = (ui: *UI_State, slot: *Node) {
            ref := cast(*Menu_Row) slot.paint_data;
            item := ref.state.items[ref.index];
            t := theme();
            color := ifx item.enabled then t.text else t.text_muted;

            if item.checked draw_icon(ui, .CHECK, slot.rect, color);
            else draw_icon(ui, item.icon, slot.rect, color);
        };

        label(it.label, .{ grow = 1, muted = !it.enabled });
        if it.shortcut.count label(it.shortcut, .{ muted = true, size = small_size() });
        if it.submenu.count icon(.CHEVRON_RIGHT, .{ size = 12, muted = true });

        end_container(context.ui);
        array_add(*state.rows, row);
    }

    if request.options.keyboard {
        first := request.options.active;
        if first <= 0 || first >= state.items.count || !pickable(state.items[first]) first = next_pickable(state, -1, 1);
        set(state.active, first);
    }
}

pickable :: (item: Menu_Entry) -> bool {
    return item.enabled && !item.separator;
}

// The index of the next item that can be picked, `step` away from `from`, wrapping round.
next_pickable :: (state: *Menu_State, from: int, step: int) -> int {
    count := state.items.count;

    if !count return -1;

    index := from;

    for 1..count {
        index += step;
        if index >= count index = 0;
        if index < 0 index = count - 1;

        if pickable(state.items[index]) return index;
    }

    return -1;
}

menu_row_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    ref := cast(*Menu_Row) data;

    if event.kind == .MOUSE_MOVE menu_hover(ref.state, ref.index);
}

// The pointer rests on an item: highlight it, drop a submenu of another item, open its own.
menu_hover :: (state: *Menu_State, index: int) {
    item := state.items[index];

    set(state.active, ifx item.enabled then index else -1);

    if state.child && state.child_index != index {
        close_popup(.{ state.ui, state.child });
        state.child = 0;
    }

    if item.enabled && item.submenu.count && !is_open(.{ state.ui, state.child }) open_submenu(state, index, false);
}

open_submenu :: (state: *Menu_State, index: int, keyboard: bool) {
    row := state.rows[index];
    request: Menu_Request;
    request.items = state.items[index].submenu;
    request.options.keyboard = keyboard;
    request.bar = state.bar;

    // Beside the menu with a small gap, its first item level with this one (either side, as it fits).
    reach := MENU_PADDING + 3;
    anchor := UI_Rect.{ row.rect.x - reach, row.rect.y - MENU_PADDING, row.rect.w + 2 * reach, row.rect.h };
    overlay := open_menu_overlay(state.ui, anchor, *request, state.overlay, .RIGHT_OF);

    state.child = overlay.id;
    state.child_index = index;
}

// Pick an item: a submenu opens; anything else closes the whole menu and then runs its handler.
menu_select :: (state: *Menu_State, index: int, keyboard: bool) {
    item := state.items[index];

    if !pickable(item) return;

    if item.submenu.count {
        if !is_open(.{ state.ui, state.child }) open_submenu(state, index, keyboard);
        return;
    }

    handler := item.on_select;
    root := find_overlay(state.ui, state.overlay);

    while root && root.parent root = find_overlay(state.ui, root.parent);
    if root close_overlay(root);

    if handler.proc handler.proc(handler.data);
}

// Moves through and picks a menu's items from the keyboard. Takes every key while the menu is open.
menu_key :: (data: *void, overlay: *Overlay, event: Input_Event) -> bool {
    state := cast(*Menu_State) data;
    active := peek(state.active);

    if event.key == {
        case .ARROW_DOWN;
            set(state.active, next_pickable(state, active, 1));
        case .ARROW_UP;
            set(state.active, next_pickable(state, ifx active < 0 then 0 else active, -1));
        case .HOME;
            set(state.active, next_pickable(state, -1, 1));
        case .END;
            set(state.active, next_pickable(state, 0, -1));
        case .ENTER; #through;
        case .SPACEBAR;
            if active >= 0 menu_select(state, active, true);
        case .ARROW_RIGHT;
            if active >= 0 && state.items[active].submenu.count && state.items[active].enabled menu_select(state, active, true);
            else if state.bar && !overlay.parent bar_step(state.bar, 1);
        case .ARROW_LEFT;
            if overlay.parent close_overlay(overlay);
            else if state.bar bar_step(state.bar, -1);
        case; // other keys do nothing, but the open menu still takes them
    }

    return true;
}

// The widget that a menu's handlers point into is going away: close the menu and its submenus without telling it.
abandon_menu :: (popup: Popup) {
    if !popup.ui return;

    overlay := find_overlay(popup.ui, popup.id);

    if !overlay return;

    overlay.options.on_close = .{};
    close_overlay(overlay);
}

// ---- menu bar ----

bar_state_of :: (node: *Node) -> *Menu_Bar_State {
    if !node || node.role != .MENU_BAR || !node.children.count return null;

    header := node.children[0];
    if !header.on_input.data return null;

    return (cast(*Bar_Header) header.on_input.data).bar;
}

bar_header_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    ref := cast(*Bar_Header) data;

    if event.kind != .MOUSE_MOVE return;

    open := peek(ref.bar.open_index);

    if open >= 0 && open != ref.index {
        bar_open(ref.bar, ref.index, false);
        ref.bar.hover_opened = true;
    }
}

bar_open :: (bar: *Menu_Bar_State, index: int, keyboard: bool) {
    if index < 0 || index >= bar.menus.count return;

    bar.hover_opened = false;

    close_popup(bar.open);

    menu := bar.menus[index];
    items := menu.items;
    filled: [..] Menu_Entry;
    filled.allocator = temp;

    if menu.fill {
        menu.fill(menu.data, *filled);
        items = filled;
    }

    request: Menu_Request;
    request.items = items;
    request.bar = bar;
    request.options.keyboard = keyboard;

    // The popup closes by an outside click or Escape without the bar being asked; the handler keeps the bar's state true.
    options: Popup_Options;
    options.placement = .BELOW;
    options.captures_keys = true;
    options.on_close = handler(bar, (bar: *Menu_Bar_State) {
        set(bar.open_index, -1);
    });
    options.style = .{ padding = MENU_PADDING, min_width = 0 };

    overlay := open_overlay(bar.ui, bar.headers[index].rect, .MENU, .MENU, options, *request, build_menu);
    overlay.keeps_open_over = bar.node; // a press on another title switches menus instead of only closing this one

    bar.open = .{ bar.ui, overlay.id };
    set(bar.open_index, index);
}

bar_step :: (bar: *Menu_Bar_State, delta: int) {
    index := peek(bar.open_index);

    if index < 0 return;

    count := bar.menus.count;
    bar_open(bar, (index + delta + count) % count, true);
}

// ---- drop-down ----

dropdown_text :: (state: *Dropdown_State) -> string {
    index := get(state.selected);

    if index < 0 || index >= state.choices.count return "";

    return state.choices[index];
}

dropdown_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    state := cast(*Dropdown_State) data;

    if event.kind != .KEY || event.repeat return;

    if event.key == .ENTER || event.key == .SPACEBAR || event.key == .ARROW_DOWN dropdown_toggle(state, true);
}

dropdown_toggle :: (state: *Dropdown_State, keyboard: bool) {
    ui := state.node.ui;

    if is_open(state.popup) {
        close_popup(state.popup);
        return;
    }

    items: [..] Menu_Entry;
    items.allocator = temp;
    chosen := peek(state.selected);

    for state.choices {
        pick := *state.picks[it_index];

        array_add(*items, .{
            label = it,
            checked = it_index == chosen,
            on_select = handler(pick, (pick: *Dropdown_Pick) {
                set(pick.state.selected, pick.index);
                change := pick.state.on_change;
                if change.proc change.proc(change.data);
            })
        });
    }

    options: Menu_Options;
    options.min_width = state.node.rect.w;
    options.keyboard = keyboard;
    options.active = chosen;

    state.popup = open_menu(ui, items, state.node.rect, options);
}
