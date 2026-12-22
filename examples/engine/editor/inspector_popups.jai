// The inspector's searchable lists: the Add Component popup (grouped by category), the asset picker
// (with thumbnails) and the entity picker. All are one popup: a search field over a scrolling list;
// Up and Down move the highlight, Enter picks it, a click picks a row, Escape closes.

LIST_ROW_HEIGHT :: 26.0;
LIST_HEADER_HEIGHT :: 24.0;
LIST_MAX_HEIGHT :: 300.0;

// One choice in a list.
Pick_Item :: struct {
    id: s64; // for the owner of the list to tell choices apart
    name: string; // owned by the request
    category: string; // owned by the request; items are grouped under it when any has one
    icon: Icon;
    tint: Color;
    asset: bool; // draws the asset's picture
    asset_type: *Asset_Type;
    index: u32;
    generation: u32;
    none: bool; // "None": clears the value
    font_file: string; // owned by the request: the row's name is drawn in this font
    face_index: s32;
    warning: string; // owned by the request: why the choice is marked (a font that may not be shipped)
}

// What a list popup shows and does. Allocate it with `New`: closing the popup frees it, and `data`.
Pick_Request :: struct {
    ed: *Editor;
    items: [..] Pick_Item;
    placeholder: string;
    pick: (data: *void, item: *Pick_Item);
    data: *void; // allocated with `New`, freed with the request
    current: s64 = -1; // the item that is the value now: shown with a check mark
    width: float = 280;
    popup: Popup;
}

Pick_Row :: struct {
    header: bool;
    text: string;
    item: *Pick_Item;
}

Pick_State :: struct {
    request: *Pick_Request;
    edit: Text_Edit;
    rows: [..] Pick_Row; // what the query leaves, headers included
    highlight: int; // index into `rows` of an item row
    version: *Signal(int);
    epoch: u64;
    scroller: *Node;
    field: *Node;
    prev_input: Input_Handler;
}

// Adds a choice to a request (the strings are copied).
pick_add :: (request: *Pick_Request, item: Pick_Item) {
    copy := item;
    copy.name = copy_string(item.name);
    copy.category = copy_string(item.category);
    copy.font_file = copy_string(item.font_file);
    copy.warning = copy_string(item.warning);
    array_add(*request.items, copy);
}

free_pick_request :: (request: *Pick_Request) {
    for request.items {
        Basic.free(it.name.data);
        Basic.free(it.category.data);
        Basic.free(it.font_file.data);
        Basic.free(it.warning.data);
    }

    array_free(request.items);
    if request.data Basic.free(request.data);

    Basic.free(request);
}

// Rebuilds `rows` from the query: items whose name or category has it, under a header per category.
pick_filter :: (state: *Pick_State) {
    state.rows.count = 0;
    query := contents(*state.edit);
    last_category := "";
    first_item := -1;

    for *state.request.items {
        if !pick_matches(it, query) continue;

        if it.category.count && it.category != last_category {
            array_add(*state.rows, .{ header = true, text = it.category });
            last_category = it.category;
        }

        if first_item < 0 || (it.id == state.request.current && !query.count) first_item = state.rows.count;

        array_add(*state.rows, .{ text = it.name, item = it });
    }

    state.highlight = ifx first_item >= 0 then first_item else 0;
    state.epoch += 1;
    set(state.version, cast(int) state.epoch);
}

// Whether an item's name or category has `query` in it, whatever the case. Everything matches "".
//
// ```jai
// assert(pick_matches(.{ name = "DejaVu Sans", category = "Installed fonts" }, "deja"));
// assert(!pick_matches(.{ name = "DejaVu Sans" }, "serif"));
// ```
pick_matches :: (item: Pick_Item, query: string) -> bool {
    return !query.count || contains_nocase(item.name, query) || contains_nocase(item.category, query);
}

pick_refilter :: (state: *Pick_State) {
    pick_filter(state);
}

// The y of a row's top in the list.
pick_row_top :: (state: *Pick_State, index: int) -> float {
    y := 0.0;
    for 0..index - 1 y += ifx state.rows[it].header then LIST_HEADER_HEIGHT else LIST_ROW_HEIGHT;
    return y;
}

// Moves the highlight to the next item row in a direction and scrolls it into view.
pick_move :: (state: *Pick_State, step: int) {
    at := state.highlight + step;

    while at >= 0 && at < state.rows.count && state.rows[at].header at += step;
    if at < 0 || at >= state.rows.count return;

    state.highlight = at;
    state.epoch += 1;

    top := pick_row_top(state, at);
    node := state.scroller;

    if node {
        if top < node.scroll_y node.scroll_y = top;
        else if top + LIST_ROW_HEIGHT > node.scroll_y + node.rect.h node.scroll_y = top + LIST_ROW_HEIGHT - node.rect.h;
    }

    set(state.version, cast(int) state.epoch);
}

// Picks a row's item and closes the popup.
pick_choose :: (state: *Pick_State, index: int) {
    if index < 0 || index >= state.rows.count || state.rows[index].header return;

    request := state.request;
    item := state.rows[index].item;

    popup := request.popup;

    request.pick(request.data, item);
    close_popup(popup);
}

pick_enter :: (state: *Pick_State) {
    pick_choose(state, state.highlight);
}

// Up, Down and Enter move and pick; everything else is typing in the search field.
pick_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    state := cast(*Pick_State) data;

    if event.kind == .KEY {
        if event.key == .ARROW_DOWN {
            pick_move(state, 1);
            return;
        }

        if event.key == .ARROW_UP {
            pick_move(state, -1);
            return;
        }

        if event.key == .ENTER {
            pick_enter(state);
            return;
        }
    }

    if state.prev_input.proc state.prev_input.proc(state.prev_input.data, ui, node, event);
}

Pick_Row_Data :: struct {
    state: *Pick_State;
    index: int;
}

pick_row_click :: (data: *Pick_Row_Data) {
    pick_choose(data.state, data.index);
}

pick_row_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Pick_Row_Data) node.paint_data;
    state := data.state;
    t := theme();
    r := node.rect;

    if data.index >= state.rows.count return;

    row := state.rows[data.index];

    if row.header {
        style := small_text(t.text_muted);
        draw_text_in(ui, .{ r.x, r.y + 4, r.w, r.h - 4 }, r.x + 8, row.text, style);
        return;
    }

    hovered := interaction_of(node).hovered;
    pill := UI_Rect.{ r.x + 2, r.y + 1, r.w - 4, r.h - 2 };

    if data.index == state.highlight draw_rect(ui, pill, faded(t.accent, 0.11), 4);
    else if hovered draw_rect(ui, pill, faded(t.surface_hover, 0.9), 4);

    item := row.item;
    tile := UI_Rect.{ r.x + 6, r.y + 3, r.h - 6, r.h - 6 };
    drawn := false;

    if item.asset && !item.none {
        thumb := thumbnail_for(state.request.ed, item.asset_type, item.index, item.generation);

        if thumb && thumb.ready {
            draw_image(ui, tile, thumb.image, thumb.serial);
            drawn = true;
        }
    }

    if !drawn draw_icon_tile(ui, tile, item.icon, item.tint);

    style := control_text(item.none || item.warning.count > 0);

    // A font is shown in its own face.
    if item.font_file.count style.font = preview_font(ui, item.font_file, item.face_index);

    right := r.x + r.w - 26;

    if item.warning.count {
        draw_icon(ui, .WARNING, .{ right - 18, r.y + 5, 16, r.h - 10 }, t.warning);
        right -= 22;
    }

    draw_text_in(ui, .{ r.x, r.y, right - r.x, r.h }, tile.x + tile.w + 8, row.text, style);

    if item.id == state.request.current && !item.none {
        draw_icon(ui, .CHECK, .{ r.x + r.w - 22, r.y + 5, 16, r.h - 10 }, t.accent);
    }
}

pick_row_key :: (state: *Pick_State, index: int) -> u64 {
    return (state.epoch << 24) | cast(u64) index;
}

// Builds the popup's content.
build_pick_list :: (request: *Pick_Request) {
    state := scoped_new(Pick_State);
    state.request = request;
    state.version = signal(0);
    state.edit.single_line = true;

    on_cleanup(state, (state: *Pick_State) {
        free(*state.edit);
        array_free(state.rows);
    });

    for column(.{ gap = 6, width = request.width }) {
        state.field = text_field(*state.edit, .{ grow = 1, placeholder = request.placeholder, on_change = handler(state, pick_refilter), on_submit = handler(state, pick_enter) });
        state.prev_input = state.field.on_input;
        state.field.on_input = .{ pick_input, state };

        pick_filter(state);

        height := 0.0;
        for state.rows height += ifx it.header then LIST_HEADER_HEIGHT else LIST_ROW_HEIGHT;

        if !state.rows.count label("Nothing matches", .{ muted = true, padding = 6 });

        // The list is as tall as it needs, up to a limit, so the popup does not jump as the query narrows.
        list := scroll(.{ height = min(max(pick_total_height(request), LIST_ROW_HEIGHT), LIST_MAX_HEIGHT) });

        state.scroller = list.node;

        for list {
            for column(.{ grow = 1 }) {
                each(state, (state: *Pick_State) -> int {
                    get(state.version);
                    return state.rows.count;
                }, pick_row_key, (state: *Pick_State, item: *Each_Item) {
                    index := cast(int) (item.key & 0xFF_FFFF);
                    data := scoped_new(Pick_Row_Data);
                    data.state = state;
                    data.index = index;

                    header := index < state.rows.count && state.rows[index].header;
                    node := widget(.LEAF, .CUSTOM, .{ grow = 1, height = ifx header then LIST_HEADER_HEIGHT else LIST_ROW_HEIGHT });
                    node.pointer = !header;
                    node.paint = pick_row_paint;
                    node.paint_data = data;
                    node.on_click = handler(data, pick_row_click);
                    if index < state.rows.count set_label(node, state.rows[index].text);

                    // A marked choice says why.
                    if !header && index < state.rows.count && state.rows[index].item.warning.count {
                        tooltip(node, tprint("%\n%", state.rows[index].text, state.rows[index].item.warning));
                    }
                });
            }
        }

        focus_node(context.ui, state.field);
    }
}

// The height of the whole unfiltered list.
pick_total_height :: (request: *Pick_Request) -> float {
    height := 0.0;
    last := "";

    for request.items {
        if it.category.count && it.category != last {
            height += LIST_HEADER_HEIGHT;
            last = it.category;
        }

        height += LIST_ROW_HEIGHT;
    }

    return height;
}

// Opens a list popup below `anchor`. The request is freed when the popup closes.
open_pick_list :: (ed: *Editor, anchor: UI_Rect, request: *Pick_Request) -> Popup {
    request.ed = ed;

    // Opaque, so the pane behind does not show through the list.
    push_ui(ed.ui);
    raised := theme().surface_raised;

    pop_ui();

    request.popup = popup(ed.ui, anchor, request, build_pick_list, .{
        on_close = handler(request, free_pick_request),
        style = .{ padding = 8, radius = 8, background = .{ raised.r, raised.g, raised.b, 1 } },
    });

    return request.popup;
}

// --- Add Component ---

Add_Pick :: struct {
    entity: Entity;
}

add_component_pick :: (data: *void, item: *Pick_Item) {
    pick := cast(*Add_Pick) data;
    request_ed := current_pick_editor;
    add_component_all(request_ed, pick.entity, *component_registry[item.id]);
}

// The editor a pick callback belongs to (set while a list is open: there is one inspector).
current_pick_editor: *Editor;

// Opens the Add Component list for an entity: every component type it lacks, by category.
open_add_component :: (ed: *Editor, anchor: UI_Rect, e: Entity) -> Popup {
    request := New(Pick_Request);
    request.placeholder = "Search components";
    request.pick = add_component_pick;
    request.width = max(anchor.w, 240);

    pick := New(Add_Pick);
    pick.entity = e;
    request.data = pick;
    current_pick_editor = ed;

    // Grouped: collect, then sort by category so the headers are contiguous.
    infos := addable_components(ed, e);

    // By name inside a category: registration order depends on what ran before.
    Sort.quick_sort(infos, (a: *Component_Info, b: *Component_Info) -> s64 {
        return compare_strings(a.name, b.name);
    });

    categories := string.["Core", "Rendering", "Physics", "Audio", "Effects", "Animation", "Navigation", "Scripts", "Prefabs", "Other"];

    for category: categories {
        for info: infos {
            icon, tint, name := component_look(info.name);
            if name != category continue;

            pick_add(request, .{ id = info.id, name = pretty_name(info.name), category = name, icon = icon, tint = tint });
        }
    }

    return open_pick_list(ed, anchor, request);
}

// --- Asset and entity pickers ---

Slot_Pick :: struct {
    ed: *Editor;
    target: Edit_Target;
    field: Field;
}

slot_pick :: (data: *void, item: *Pick_Item) {
    pick := cast(*Slot_Pick) data;
    raw := u32.[item.index, item.generation];
    if item.none raw = u32.[0, 0];

    edit_all(pick.ed, pick.target, pick.field, bytes_of(*raw));
}

// Opens the asset list of one type for a handle field: "None" first, then every asset of the type
// with its picture.
open_asset_picker :: (ed: *Editor, anchor: UI_Rect, type: *Asset_Type, target: Edit_Target, field: Field) -> Popup {
    request := New(Pick_Request);
    request.placeholder = "Search assets";
    request.pick = slot_pick;
    request.width = max(anchor.w, 260);

    pick := New(Slot_Pick);
    pick.ed = ed;
    pick.target = target;
    pick.field = field;
    request.data = pick;

    icon, tint := asset_icon(type);

    pick_add(request, .{ id = -2, name = "None", icon = .CLOSE, none = true });

    current: [2] u32;
    base := target_base(ed.game, target);

    if base current = (cast(*[2] u32) (base + field.offset)).*;

    for asset_entries(ed.game, type) {
        id := ((cast(s64) it.generation) << 32) | cast(s64) it.index;
        pick_add(request, .{ id = id, name = it.name, icon = icon, tint = tint, asset = true, asset_type = type, index = it.index, generation = it.generation });
        if it.index == current[0] && it.generation == current[1] request.current = id;
    }

    return open_pick_list(ed, anchor, request);
}

// Opens the entity list for an entity field: "None", then every entity by name.
open_entity_picker :: (ed: *Editor, anchor: UI_Rect, target: Edit_Target, field: Field) -> Popup {
    request := New(Pick_Request);
    request.placeholder = "Search entities";
    request.pick = slot_pick;
    request.width = max(anchor.w, 260);

    pick := New(Slot_Pick);
    pick.ed = ed;
    pick.target = target;
    pick.field = field;
    request.data = pick;

    pick_add(request, .{ id = -2, name = "None", icon = .CLOSE, none = true });

    current: [2] u32;
    base := target_base(ed.game, target);

    if base current = (cast(*[2] u32) (base + field.offset)).*;

    world := *ed.game.world;

    for entity: all_entities(ed) {
        if it_index >= 500 break;

        name := name_of(world, entity);
        if !name.count name = tprint("Entity #%", entity.index);

        icon, tint := entity_icon(ed.game, entity);
        id := ((cast(s64) entity.generation) << 32) | cast(s64) entity.index;

        pick_add(request, .{ id = id, name = name, icon = icon, tint = tint, index = entity.index, generation = entity.generation });
        if entity.index == current[0] && entity.generation == current[1] request.current = id;

    }

    return open_pick_list(ed, anchor, request);
}

// Every live entity. In temporary storage.
all_entities :: (ed: *Editor) -> [..] Entity {
    list: [..] Entity;
    list.allocator = temp;

    for query(*ed.game.world, .[]) {
        for e: entities(it) array_add(*list, e);
    }

    return list;
}
