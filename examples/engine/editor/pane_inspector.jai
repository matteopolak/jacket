// The inspector pane: the selected entity's header, then every component as a card of editing
// widgets built by reflection over the component's type, then an Add Component button. With several
// entities selected it shows the components they share and edits them all. Adding, removing and
// editing are undoable like every edit.

// The components the inspector lists for an entity, in id order: not `@Hidden`.
inspector_components :: (ed: *Editor, e: Entity) -> [..] Component_Ref {
    list: [..] Component_Ref;
    list.allocator = temp;

    for ref: components_of(*ed.game.world, e) {
        if is_inspectable(ref.info) array_add(*list, ref);
    }

    return list;
}

// The components the inspector draws a card for: those of the primary entity (not its name or
// parent, which the header and the hierarchy show) that every selected entity has.
inspector_cards :: (ed: *Editor, e: Entity) -> [..] Component_Ref {
    list: [..] Component_Ref;
    list.allocator = temp;

    for ref: inspector_components(ed, e) {
        if ref.info.type == Name || ref.info.type == Parent continue;

        shared := true;
        for ed.selection if !has_raw(*ed.game.world, it, ref.info.id) shared = false;

        if shared array_add(*list, ref);
    }

    return list;
}

// The component types that can still be added to an entity, by name. In temporary storage.
addable_components :: (ed: *Editor, e: Entity) -> [..] *Component_Info {
    list: [..] *Component_Info;
    list.allocator = temp;

    for *info: component_registry {
        if !is_inspectable(info) || (info.flags & .TRANSIENT) continue;
        if info.type == Name || info.type == Parent continue;
        if has_raw(*ed.game.world, e, info.id) continue;
        array_add(*list, info);
    }

    return list;
}

// --- The header ---

Header_State :: struct {
    ed: *Editor;
    entity: Entity;
    edit: Text_Edit;
    was_focused: bool;
}

header_commit :: (state: *Header_State) {
    ed := state.ed;
    if !alive(*ed.game.world, state.entity) return;

    text := contents(*state.edit);
    if text != name_of(*ed.game.world, state.entity) rename_entity(ed, state.entity, text);
}

header_focus_watch :: (state: *Header_State, node: *Node) {
    focused := interaction_of(node).focused;

    if focused state.was_focused = true;
    else if state.was_focused {
        state.was_focused = false;
        header_commit(state);
    }
}

Visible_Toggle :: struct {
    ed: *Editor;
    entity: Entity;
}

// The field and target of `Mesh_Renderer.visible` of an entity.
visible_field :: (ed: *Editor, e: Entity) -> Field, Edit_Target, bool {
    fields := struct_fields(type_info(Mesh_Renderer),, temp);
    field := find_field(fields, "visible");

    return field.*, component_target(e, component_id(Mesh_Renderer)), has(*ed.game.world, e, Mesh_Renderer);
}

// Whether the entity's renderer is visible.
entity_visible :: (ed: *Editor, e: Entity) -> bool {
    renderer := get(*ed.game.world, e, Mesh_Renderer);
    return renderer != null && renderer.visible;
}

// Shows or hides the selected entities' renderers as one undo step.
set_selection_visible :: (ed: *Editor, e: Entity, visible: bool) {
    field, target, ok := visible_field(ed, e);
    if !ok return;

    edit_all(ed, target, field, bytes_of(*visible));
}

visible_paint :: (ui: *UI_State, node: *Node) {
    toggle := cast(*Visible_Toggle) node.paint_data;

    get(toggle.ed.values_signal);
    t := theme();

    visible := entity_visible(toggle.ed, toggle.entity);
    hovered := interaction_of(node).hovered;

    if hovered draw_rect(ui, node.rect, faded(t.surface_hover, 0.9), 4);

    draw_icon(ui, ifx visible then Icon.EYE else Icon.EYE_OFF, inset(node.rect, 3), ifx visible then t.text else t.text_muted);
}

visible_click :: (toggle: *Visible_Toggle) {
    set_selection_visible(toggle.ed, toggle.entity, !entity_visible(toggle.ed, toggle.entity));
}

// The entity header: kind icon, editable name, visibility, and a muted line with the id.
inspector_header :: (ed: *Editor, e: Entity) {
    world := *ed.game.world;
    multi := ed.selection.count > 1;

    for column(.{ gap = 2, padding_x = 10, padding_y = 8 }) {
        for row(.{ gap = 8, align = .CENTER }) {
            icon_kind, tint := entity_icon(ed.game, e);

            tile := widget(.LEAF, .CUSTOM, .{ width = 28, height = 28 });
            tile.paint_data = scoped_new(Header_Tile);
            (cast(*Header_Tile) tile.paint_data).* = .{ icon_kind, tint };

            tile.paint = (ui: *UI_State, node: *Node) {
                data := cast(*Header_Tile) node.paint_data;
                draw_icon_tile(ui, node.rect, data.icon, data.tint);
            };

            if multi {
                label(tprint("% objects", ed.selection.count), .{ grow = 1, size = theme().font_size + 1 });
            } else {
                state := scoped_new(Header_State);
                state.ed = ed;
                state.entity = e;
                state.edit.single_line = true;
                set_contents(*state.edit, name_of(world, e));

                on_cleanup(state, (state: *Header_State) {
                    free(*state.edit);
                });

                field := text_field(*state.edit, .{ grow = 1, placeholder = "Name", on_submit = handler(state, header_commit) });

                set_label(field, "Entity name");
                bind(field, state, header_focus_watch);
            }

            if has(world, e, Mesh_Renderer) {
                toggle := scoped_new(Visible_Toggle);
                toggle.ed = ed;
                toggle.entity = e;

                node := widget(.LEAF, .CUSTOM, .{ width = 24, height = 24 });
                node.pointer = true;
                node.focusable = true;
                node.paint = visible_paint;
                node.paint_data = toggle;
                node.on_click = handler(toggle, visible_click);
                set_label(node, "Visible");
                tooltip(node, "Show or hide in the viewport");
            }
        }

        line := ifx multi then tprint("% entities selected, editing the components they share", ed.selection.count) else tprint("Entity #%  ·  % components", e.index, inspector_cards(ed, e).count + 1);

        label(line, .{ muted = true, size = theme().font_size - 1, padding = 0 });
    }
}

Header_Tile :: struct {
    icon: Icon;
    tint: Color;
}

// --- Component cards ---

Card_Action :: struct {
    ed: *Editor;
    entity: Entity;
    component: s32;
    kebab: *Node;
    header: *Node;
}

card_info :: (action: *Card_Action) -> *Component_Info {
    return *component_registry[action.component];
}

card_toggle_fold :: (action: *Card_Action) {
    set_component_folded(action.ed, action.component, !component_folded(action.component));
}

card_reset :: (action: *Card_Action) {
    reset_component(action.ed, action.entity, card_info(action));
}

card_copy :: (action: *Card_Action) {
    copy_component(action.ed, action.entity, card_info(action));
}

card_paste :: (action: *Card_Action) {
    paste_component(action.ed, action.entity, card_info(action));
}

card_remove :: (action: *Card_Action) {
    remove_component_all(action.ed, action.entity, card_info(action));
}

// The kebab menu's entries for a component.
card_menu_items :: (action: *Card_Action) -> [..] Menu_Entry {
    info := card_info(action);

    items: [..] Menu_Entry;
    items.allocator = temp;

    array_add(*items, .{ label = "Reset to defaults", icon = .REFRESH, on_select = handler(action, card_reset) });
    array_add(*items, menu_separator());
    array_add(*items, .{ label = "Copy values", icon = .COPY, on_select = handler(action, card_copy) });
    array_add(*items, .{ label = "Paste values", icon = .FILE, enabled = can_paste_component(info), on_select = handler(action, card_paste) });

    if info.type != Transform {
        array_add(*items, menu_separator());
        array_add(*items, .{ label = "Remove component", icon = .TRASH, on_select = handler(action, card_remove) });
    }

    return items;
}

card_open_menu :: (action: *Card_Action) {
    open_menu(action.ed.ui, card_menu_items(action), action.kebab.rect, .{ min_width = 180 });
}

card_context_menu :: (action: *Card_Action) {
    context_menu(action.ed.ui, card_menu_items(action), .{ min_width = 180 });
}

card_header_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    action := cast(*Card_Action) data;
    if event.kind == .MOUSE_DOWN && event.button == .RIGHT card_context_menu(action);
}

// Styles a card: a faint raised surface with a hairline border.
card_look :: (owner: *Node, node: *Node) {
    t := theme();
    s := node.style;
    s.background = faded(t.surface_raised, 0.55);
    s.border = 1;
    s.border_color = faded(t.outline, 0.5);
    s.radius = 6;
    s.shadow = .{ color = .{ 0, 0, 0, 0.18 }, blur = 6, offset_y = 1 };
    set_style(node, s);
}

// A card's header looks hovered under the pointer.
card_header_look :: (action: *Card_Action, node: *Node) {
    t := theme();
    s := node.style;
    s.background = ifx interaction_of(node).hovered then faded(t.surface_hover, 0.6) else Color.{};
    s.radius = 6;
    set_style(node, s);
}

// One component's card: a header with fold chevron, icon, title and menu, then its fields.
component_card :: (ed: *Editor, e: Entity, ref: Component_Ref) {
    info := ref.info;
    folded := component_folded(info.id);
    t := theme();

    action := scoped_new(Card_Action);
    action.ed = ed;
    action.entity = e;
    action.component = info.id;

    card := column(.{ gap = 0 });

    bind(card.node, card.node, card_look);

    for card {
        header := row(.{ gap = 6, align = .CENTER, padding_x = 6, min_height = 28 });
        header.node.pointer = true;
        header.node.focusable = true;
        header.node.on_click = handler(action, card_toggle_fold);
        header.node.on_input = .{ card_header_input, action };
        header.node.all_buttons = true;
        set_label(header.node, tprint("% card", info.name));
        bind(header.node, action, card_header_look);
        action.header = header.node;

        for header {
            icon(ifx folded then Icon.CHEVRON_RIGHT else Icon.CHEVRON_DOWN, .{ size = theme().icon_size - 1, muted = true });

            icon_kind, tint := component_icon(ed, e, info);

            icon(icon_kind, .{ size = theme().control_size, color = ifx tint.a > 0 then tint else t.text_muted });

            label(pretty_name(info.name), .{ grow = 1, padding = 0 });

            action.kebab = button("", .{ variant = .SUBTLE, icon = .MORE, tooltip = "Component menu", on_click = handler(action, card_open_menu) });
        }

        if !folded {
            for column(.{ gap = 4, padding = 8, padding_y = 2 }) {
                show_fields := true;

                inspector := find_inspector(ed, info.id);

                if inspector show_fields = plugin_inspector_body(ed, inspector, e);

                if show_fields {
                    fields := struct_fields(info.info,, temp);
                    struct_editor(ed, component_target(e, info.id), fields);
                }
            }
        }
    }
}

// --- Add Component ---

Add_Button :: struct {
    ed: *Editor;
    entity: Entity;
    node: *Node;
}

add_button_click :: (button: *Add_Button) {
    open_add_component(button.ed, button.node.rect, button.entity);
}

// --- The pane ---

// The inspector's content for the current selection.
inspector_body :: (ed: *Editor) {
    e := selected_entity(ed);

    if !is_valid(e) {
        actions: [2] Empty_Action = .[
            .{ label = "Add Empty Entity", icon = .PLUS, on_select = handler(ed, (ed: *Editor) {
                create_entity(ed, .EMPTY, camera_pivot(ed.camera));
            }) },
            .{ label = "Select All", icon = .SELECT, shortcut = "Ctrl+A", on_select = handler(ed, select_all) }
        ];

        empty_state("Nothing selected, how about:", actions, .{ icon = .SELECT });
        return;
    }

    inspector_header(ed, e);

    for scroll(.{ grow = 1 }) {
        for column(.{ gap = 6, padding = 8 }) {
            for ref: inspector_cards(ed, e) component_card(ed, e, ref);

            add := scoped_new(Add_Button);
            add.ed = ed;
            add.entity = e;
            add.node = button("Add Component", .{ icon = .ADD_COMPONENT, on_click = handler(add, add_button_click), tooltip = "Add a component to the selection" });
            s := add.node.style;
            s.height = 30;
            set_style(add.node, s);
        }
    }
}

// Builds the inspector pane.
build_inspector_pane :: (ed: *Editor) {
    for column(.{ grow = 1 }) {
        each(ed, (ed: *Editor) -> int {
            get(ed.structure_signal);
            return 1;
        }, (ed: *Editor, index: int) -> u64 {
            return cast(u64) ed.structure_rev;
        }, (ed: *Editor, item: *Each_Item) {
            for column(.{ grow = 1 }) {
                inspector_body(ed);
            }
        });
    }
}
