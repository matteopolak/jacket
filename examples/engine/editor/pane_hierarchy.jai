// The hierarchy pane: the scene as a tree of entities, each row with its kind's icon. Click selects
// (ctrl toggles, shift adds), the chevron folds, the eye hides a mesh, a double click or F2 renames.
// Dragging rows drops them onto another row (as its children), above or below it (as its siblings)
// or onto empty space (unparented); prefabs dragged from the asset browser are placed the same way.
// A right click opens the entity's menu; the "+" button and a right click on empty space open the
// create menu. The tree itself is a model (`hierarchy_rows`) that tests drive without a window.

// One visible line of the tree.
Tree_Row :: struct {
    entity: Entity;
    depth: s32;
    has_children: bool;
    expanded: bool;
}

HIERARCHY_ROW_HEIGHT :: 24.0;
HIERARCHY_INDENT :: 14.0;

// Where a row drop lands relative to the row under the pointer.
Drop_Zone :: enum u8 {
    ONTO; // the row becomes the parent
    BEFORE; // a sibling: the row's parent becomes the parent
    AFTER;
}

// The entity's name for display: its `Name`, or "Entity #index".
display_name :: (world: *World, e: Entity) -> string {
    name := name_of(world, e);
    if name.count return name;
    return tprint("Entity #%", e.index);
}

// Whether the tree shows the entity's children.
is_expanded :: (ed: *Editor, e: Entity) -> bool {
    for ed.collapsed if it == e return false;
    return true;
}

// Folds or unfolds an entity in the tree.
set_expanded :: (ed: *Editor, e: Entity, expanded: bool) {
    for ed.collapsed {
        if it == e {
            if expanded {
                array_unordered_remove_by_index(*ed.collapsed, it_index);
                bump_structure(ed);
            }

            return;
        }
    }

    if !expanded {
        array_add(*ed.collapsed, e);
        bump_structure(ed);
    }
}

// The entities in the tree's order: roots by index, each followed by its folded-out children by index.
// With a `filter` the tree is flat: the entities whose name contains it. The rows are in temporary storage.
hierarchy_rows :: (ed: *Editor, filter := "") -> [..] Tree_Row {
    rows: [..] Tree_Row;
    rows.allocator = temp;
    world := *ed.game.world;

    if filter.count {
        needle := to_lower_copy(filter,, temp);

        for e: scene_entities(world) {
            if contains(to_lower_copy(display_name(world, e),, temp), needle) array_add(*rows, .{ entity = e });
        }

        return rows;
    }

    for e: scene_entities(world) {
        if !is_valid(parent_of(world, e)) add_tree_rows(ed, e, 0, *rows);
    }

    return rows;
}

add_tree_rows :: (ed: *Editor, e: Entity, depth: s32, rows: *[..] Tree_Row) {
    world := *ed.game.world;
    children := children_of(world, e);

    // Children by index, so the tree does not shuffle when storage moves.
    for a: 1..children.count - 1 {
        item := children[a];
        b := a - 1;

        while b >= 0 && children[b].index > item.index {
            children[b + 1] = children[b];
            b -= 1;
        }

        children[b + 1] = item;
    }

    expanded := is_expanded(ed, e);

    array_add(rows, .{ entity = e, depth = depth, has_children = children.count > 0, expanded = expanded });

    if expanded for children add_tree_rows(ed, it, depth + 1, rows);
}

// Makes the selection the way a click on a row would: plain click selects it, ctrl toggles, shift adds.
hierarchy_click :: (ed: *Editor, e: Entity, mods: Modifiers) {
    if mods.ctrl || mods.super toggle_select(ed, e);
    else if mods.shift select_add(ed, e);
    else select_only(ed, e);
}

// Drops the selection onto `target` (NO_ENTITY: onto empty space, which unparents). Each selected
// root keeps its place in the world. Returns how many entities moved.
hierarchy_drop :: (ed: *Editor, target: Entity) -> int {
    return hierarchy_drop(ed, target, .ONTO);
}

// Drops the selection onto, before or after `target`. Before and after make the selection the
// target's siblings. Returns how many entities moved.
hierarchy_drop :: (ed: *Editor, target: Entity, zone: Drop_Zone) -> int {
    parent := target;
    if zone != .ONTO && is_valid(target) parent = parent_of(*ed.game.world, target);

    moved := 0;
    roots := selection_roots(ed);
    copies: [..] Entity;
    copies.allocator = temp;
    for roots array_add(*copies, it);

    begin_group(ed);

    for copies {
        if it != parent && parent_of(*ed.game.world, it) != parent && reparent(ed, it, parent) moved += 1;
    }

    end_group(ed);

    return moved;
}

// Places an instance of a prefab onto, before or after `target` (NO_ENTITY: at the root), selects
// it and records it for undo.
hierarchy_place_prefab :: (ed: *Editor, prefab: Prefab_Handle, target: Entity, zone: Drop_Zone) -> Entity {
    parent := target;
    if zone != .ONTO && is_valid(target) parent = parent_of(*ed.game.world, target);

    e := instantiate_prefab(ed.game, prefab, parent);
    if !is_valid(e) return NO_ENTITY;

    update_world_matrices(*ed.game.world);
    record_created(ed, e, "Place prefab");
    select_only(ed, e);
    after_scene_change(ed, false);

    return e;
}

// Shows or hides the entity's mesh, as one undoable edit. Returns false when it has none.
set_entity_visible :: (ed: *Editor, e: Entity, visible: bool) -> bool {
    if !has(*ed.game.world, e, Mesh_Renderer) return false;

    fields := struct_fields(type_info(Mesh_Renderer),, temp);
    field := find_field(fields, "visible");
    return set_field_bool(ed, component_target(e, component_id(Mesh_Renderer)), field.*, visible);
}

// Whether the entity's mesh is hidden.
is_hidden :: (ed: *Editor, e: Entity) -> bool {
    renderer := get(*ed.game.world, e, Mesh_Renderer);
    return renderer && !renderer.visible;
}

// Starts renaming an entity in its row.
begin_rename :: (ed: *Editor, e: Entity) {
    if !is_valid(e) || !alive(*ed.game.world, e) return;

    ed.renaming = e;
    ed.renaming_selection = ed.selection_rev;
    set_contents(*ed.rename_edit, name_of(*ed.game.world, e));
    bump_structure(ed);
}

// Ends renaming without changing the name.
cancel_rename :: (ed: *Editor) {
    if !is_valid(ed.renaming) return;
    ed.renaming = NO_ENTITY;
    bump_structure(ed);
}

rename_submit :: (ed: *Editor) {
    e := ed.renaming;
    ed.renaming = NO_ENTITY;
    if is_valid(e) && alive(*ed.game.world, e) rename_entity(ed, e, contents(*ed.rename_edit));
    bump_structure(ed);
}

// Packs an entity into a drag payload's id, and back.
entity_payload_id :: (e: Entity) -> s64 {
    return ((cast(s64) e.generation) << 32) | cast(s64) e.index;
}

payload_entity :: (id: s64) -> Entity {
    return .{ index = cast(u32) (id & 0xFFFF_FFFF), generation = cast(u32) (id >> 32) };
}

// --- The rows ---

Hierarchy_Row :: struct {
    ed: *Editor;
    row: Tree_Row;
    node: *Node;
    press_mods: Modifiers; // the modifiers of the last press, for the click that follows it
    press_handled: bool; // the last press folded the row or toggled its eye: its click does nothing
}

// Where the hierarchy shows a pending drop.
Hierarchy_Drop_State :: struct {
    entity: Entity; // NO_ENTITY: none, or empty space when `empty` is set
    zone: Drop_Zone;
    empty: bool;
}

drop_zone_of :: (fy: float) -> Drop_Zone {
    if fy < 0.25 return .BEFORE;
    if fy > 0.75 return .AFTER;
    return .ONTO;
}

chevron_rect :: (row: *Hierarchy_Row) -> UI_Rect {
    r := row.node.rect;
    return .{ r.x + 4 + row.row.depth * HIERARCHY_INDENT, r.y, 14, r.h };
}

eye_rect :: (row: *Hierarchy_Row) -> UI_Rect {
    r := row.node.rect;
    return .{ r.x + r.w - 27, r.y, 22, r.h };
}

// A square of `size` centred in `r`, on whole pixels so small icons stay crisp.
centered_square :: (r: UI_Rect, size: float) -> UI_Rect {
    return .{ floor(r.x + (r.w - size) / 2), floor(r.y + (r.h - size) / 2), size, size };
}

inside :: (r: UI_Rect, x: float, y: float) -> bool {
    return x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
}

// A hash of what the rows show apart from the selection: entities, depth, folding, names and the
// row being renamed. The rows are rebuilt only when it changes, so a press that selects a row does
// not replace the row under the pointer (which would end its drag).
hierarchy_shape :: (ed: *Editor) -> u64 {
    if is_valid(ed.renaming) && ed.renaming_selection != ed.selection_rev ed.renaming = NO_ENTITY;

    world := *ed.game.world;
    hash: u64 = 0xcbf29ce484222325;

    mix :: (hash: *u64, value: u64) {
        hash.* = (hash.* ^ value) * 0x100000001b3;
    }

    for hierarchy_rows(ed, contents(*ed.hierarchy_filter)) {
        mix(*hash, cast(u64) entity_payload_id(it.entity));
        flags: u64 = (cast(u64) it.depth) << 2;
        if it.expanded flags |= 2;
        if it.has_children flags |= 1;

        mix(*hash, flags);
        for byte: cast([] u8) display_name(world, it.entity) mix(*hash, byte);
    }

    mix(*hash, cast(u64) entity_payload_id(ed.renaming));

    return hash;
}

hierarchy_row_paint :: (ui: *UI_State, node: *Node) {
    row := cast(*Hierarchy_Row) node.paint_data;
    ed := row.ed;

    get(ed.structure_signal);
    t := theme();
    world := *ed.game.world;
    e := row.row.entity;

    if !alive(world, e) return;

    interaction := interaction_of(node);
    drop := get(ed.hierarchy_drop);
    selected := is_selected(ed, e);
    pill := UI_Rect.{ node.rect.x + 3, node.rect.y + 1, node.rect.w - 6, node.rect.h - 2 };

    if selected {
        strength := ifx e == ed.primary then 0.13 else 0.09;
        draw_rect(ui, pill, with_alpha(t.accent, strength + 0.03 * interaction.hover_t), t.radius_small);
    } else if interaction.hover_t > 0 {
        draw_rect(ui, pill, with_alpha(t.surface_hover, 0.85 * interaction.hover_t), t.radius_small);
    }

    if !drop.empty && drop.entity == e {
        if drop.zone == .ONTO {
            draw_rect(ui, pill, with_alpha(t.accent, 0.12), t.radius_small, 1, t.accent);
        } else {
            line_y := ifx drop.zone == .BEFORE then node.rect.y else node.rect.y + node.rect.h - 2;
            indent := node.rect.x + 22 + row.row.depth * HIERARCHY_INDENT;
            draw_rect(ui, .{ indent, line_y, node.rect.x + node.rect.w - 6 - indent, 2 }, t.accent, 1);
            draw_circle(ui, .{ indent, line_y + 1 }, 3, t.accent);
        }
    }

    hidden := is_hidden(ed, e);
    fade := ifx hidden then 0.45 else 1.0;

    chevron := chevron_rect(row);

    if row.row.has_children {
        draw_icon(ui, ifx row.row.expanded then Icon.CHEVRON_DOWN else .CHEVRON_RIGHT, centered_square(chevron, 12), faded(t.text_muted, 0.9));
    }

    kind, tint := entity_icon(ed.game, e);
    if tint.a <= 0 tint = t.text_muted;
    if selected && e == ed.primary && tint == t.text_muted tint = t.accent;

    icon_x := chevron.x + 15;

    draw_icon(ui, kind, centered_square(.{ icon_x, node.rect.y, 14, node.rect.h }, 14), faded(tint, fade));

    style := Text_Style.{ font = .SANS, size = t.font_size, color = faded(t.text, fade) };
    if is_prefab_root(ed, e) style.color = faded(TINT_PREFAB, fade);

    metrics := font_metrics(*ui.text, style.font, style.size);
    text_x := icon_x + 20;
    text_y := node.rect.y + (node.rect.h - metrics.line_height) / 2;

    room := node.rect.x + node.rect.w - 28 - text_x;

    draw_text(ui, text_x, text_y, elide(ui, display_name(world, e), style, room), style);

    if has(world, e, Mesh_Renderer) && (hidden || interaction.hover_t > 0) {
        eye := eye_rect(row);
        color := ifx hidden then t.text_muted else faded(t.text_muted, interaction.hover_t);
        draw_icon(ui, ifx hidden then Icon.EYE_OFF else .EYE, centered_square(eye, 14), color);
    }
}

is_prefab_root :: (ed: *Editor, e: Entity) -> bool {
    instance := get(*ed.game.world, e, Prefab_Instance);
    return instance && instance.root == e;
}

hierarchy_row_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    row := cast(*Hierarchy_Row) data;
    ed := row.ed;
    e := row.row.entity;
    x := ui.input.mouse_x;
    y := ui.input.mouse_y;

    if event.kind != .MOUSE_DOWN return;

    row.press_mods = event.mods;
    row.press_handled = false;

    if event.button == .RIGHT {
        if !is_selected(ed, e) select_only(ed, e);
        open_entity_menu(ed, e);
        return;
    }

    if event.button != .LEFT return;

    if row.row.has_children && inside(chevron_rect(row), x, y) {
        row.press_handled = true;
        set_expanded(ed, e, !row.row.expanded);
        return;
    }

    if has(*ed.game.world, e, Mesh_Renderer) && inside(eye_rect(row), x, y) {
        row.press_handled = true;
        set_entity_visible(ed, e, is_hidden(ed, e));
        return;
    }

    // A plain press on a selected row keeps the selection, so the whole selection can be dragged;
    // the click (no drag) then narrows it to this row.
    if is_selected(ed, e) && !event.mods.ctrl && !event.mods.shift && !event.mods.super return;

    hierarchy_click(ed, e, event.mods);
}

hierarchy_row_click :: (row: *Hierarchy_Row) {
    mods := row.press_mods;
    if row.press_handled || mods.ctrl || mods.shift || mods.super return;
    select_only(row.ed, row.row.entity);
}

hierarchy_row_drop :: (row: *Hierarchy_Row, payload: *Drag_Payload, info: Drop_Info) {
    ed := row.ed;

    set(ed.hierarchy_drop, .{});
    zone := drop_zone_of(info.fy);

    if payload.kind == "entity" {
        dragged := payload_entity(payload.id);
        if !is_selected(ed, dragged) select_only(ed, dragged);
        hierarchy_drop(ed, row.row.entity, zone);
    } else if payload.kind == "asset/prefab" {
        hierarchy_place_prefab(ed, prefab_from_payload(payload.id), row.row.entity, zone);
    }
}

hierarchy_row_hover :: (row: *Hierarchy_Row, payload: *Drag_Payload, info: Drop_Info) {
    state := Hierarchy_Drop_State.{ entity = row.row.entity, zone = drop_zone_of(info.fy) };
    if payload.kind == "entity" && payload_entity(payload.id) == row.row.entity state = .{};

    old := peek(row.ed.hierarchy_drop);
    if old.entity != state.entity || old.zone != state.zone || old.empty != state.empty set(row.ed.hierarchy_drop, state);
}

// A prefab handle from an asset payload's id (the pool index in the low half, the generation above).
prefab_from_payload :: (id: s64) -> Prefab_Handle {
    h: Prefab_Handle;
    h.index = cast(type_of(h.index)) (id & 0xFFFF_FFFF);
    h.generation = cast(type_of(h.generation)) (id >> 32);
    return h;
}

hierarchy_row_node :: (ed: *Editor, tree_row: Tree_Row) {
    world := *ed.game.world;

    if ed.renaming == tree_row.entity {
        for row(.{ height = HIERARCHY_ROW_HEIGHT, padding_x = 4 + tree_row.depth * HIERARCHY_INDENT + 30, align = .CENTER }) {
            field := text_field(*ed.rename_edit, .{ font = .SANS, grow = 1, on_submit = handler(ed, rename_submit) });
            focus_node(ed.ui, field);
        }

        return;
    }

    data := scoped_new(Hierarchy_Row);
    data.ed = ed;
    data.row = tree_row;

    node := widget(.LEAF, .CUSTOM, .{ height = HIERARCHY_ROW_HEIGHT });

    data.node = node;
    node.pointer = true;
    node.animated = true;
    node.all_buttons = true;
    node.paint = hierarchy_row_paint;
    node.paint_data = data;
    node.on_input = .{ hierarchy_row_input, data };
    node.on_click = handler(data, hierarchy_row_click);
    node.on_double_click = handler(data, (row: *Hierarchy_Row) {
        begin_rename(row.ed, row.row.entity);
    });
    set_label(node, display_name(world, tree_row.entity));
    set_value(node, ifx is_selected(ed, tree_row.entity) then "selected" else "");

    drag_source(node, "entity", display_name(world, tree_row.entity), entity_payload_id(tree_row.entity));
    drop_target(node, "", drop_handler(data, hierarchy_row_drop), drop_handler(data, hierarchy_row_hover));
}

hierarchy_empty_drop :: (ed: *Editor, payload: *Drag_Payload, info: Drop_Info) {
    set(ed.hierarchy_drop, .{});

    if payload.kind == "entity" {
        dragged := payload_entity(payload.id);
        if !is_selected(ed, dragged) select_only(ed, dragged);
        hierarchy_drop(ed, NO_ENTITY, .ONTO);
    } else if payload.kind == "asset/prefab" {
        hierarchy_place_prefab(ed, prefab_from_payload(payload.id), NO_ENTITY, .ONTO);
    }
}

hierarchy_empty_hover :: (ed: *Editor, payload: *Drag_Payload, info: Drop_Info) {
    if !peek(ed.hierarchy_drop).empty set(ed.hierarchy_drop, .{ empty = true });
}

hierarchy_empty_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    ed := cast(*Editor) data;
    if event.kind != .MOUSE_DOWN return;

    if event.button == .LEFT clear_selection(ed);
    if event.button == .RIGHT open_create_menu(ed, NO_ENTITY, .{ ui.input.mouse_x, ui.input.mouse_y, 0, 0 }, true);
}

hierarchy_empty_paint :: (ui: *UI_State, node: *Node) {
    ed := cast(*Editor) node.paint_data;
    if !get(ed.hierarchy_drop).empty return;

    t := theme();
    r := node.rect;

    draw_rect(ui, .{ r.x + 3, r.y + 2, r.w - 6, max(r.h - 4, 4.0) }, with_alpha(t.accent, 0.08), t.radius_small, 1, with_alpha(t.accent, 0.5));
}

// Rebuilds the tree's rows.
hierarchy_body :: (ed: *Editor) {
    if is_valid(ed.renaming) && ed.renaming_selection != ed.selection_rev ed.renaming = NO_ENTITY;

    rows := hierarchy_rows(ed, contents(*ed.hierarchy_filter));

    for scroll(.{ grow = 1, padding_y = 2 }) {
        for rows hierarchy_row_node(ed, it);

        if rows.count == 0 && contents(*ed.hierarchy_filter).count {
            for column(.{ padding = 12, align = .CENTER }) label("No matches", .{ muted = true });
        }

        // The space below the rows: clears the selection, opens the create menu, takes drops to the root.
        empty := widget(.LEAF, .CUSTOM, .{ grow = 1, min_height = 40 });
        empty.pointer = true;
        empty.all_buttons = true;
        empty.paint = hierarchy_empty_paint;
        empty.paint_data = ed;
        empty.on_input = .{ hierarchy_empty_input, ed };
        set_label(empty, "hierarchy");
        drop_target(empty, "", drop_handler(ed, hierarchy_empty_drop), drop_handler(ed, hierarchy_empty_hover));
    }
}

filter_changed :: (ed: *Editor) {
    bump_structure(ed);
}

hierarchy_add_clicked :: (ed: *Editor) {
    if !ed.hierarchy_add_button return;
    open_create_menu(ed, NO_ENTITY, ed.hierarchy_add_button.rect, false);
}

// Builds the hierarchy pane.
build_hierarchy_pane :: (ed: *Editor) {
    ed.hierarchy_drop = signal(Hierarchy_Drop_State.{});

    for column(.{ grow = 1 }) {
        for row(.{ gap = 4, padding = 6, align = .CENTER }) {
            ed.hierarchy_add_button = button("", .{ variant = .SUBTLE, icon = .PLUS, tooltip = "Create", on_click = handler(ed, hierarchy_add_clicked) });
            set_label(ed.hierarchy_add_button, "Create");

            for stack(.{ grow = 1 }) {
                text_field(*ed.hierarchy_filter, .{ font = .SANS, placeholder = "Search", grow = 1, on_change = handler(ed, filter_changed) });
            }

            button("", .{ variant = .SUBTLE, icon = .COLLAPSE_ALL, tooltip = "Collapse all", on_click = handler(ed, (ed: *Editor) {
                world := *ed.game.world;
                for e: scene_entities(world) if children_of(world, e).count set_expanded(ed, e, false);
            }) });
            button("", .{ variant = .SUBTLE, icon = .EXPAND_ALL, tooltip = "Expand all", on_click = handler(ed, (ed: *Editor) {
                if ed.collapsed.count == 0 return;
                ed.collapsed.count = 0;
                bump_structure(ed);
            }) });
        }

        each(ed, (ed: *Editor) -> int {
            get(ed.structure_signal);
            return 1;
        }, (ed: *Editor, index: int) -> u64 {
            return hierarchy_shape(ed);
        }, (ed: *Editor, item: *Each_Item) {
            hierarchy_body(ed);
        });
    }
}
