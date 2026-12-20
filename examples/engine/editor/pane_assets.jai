// The asset browser pane: a folder tree on the left (the project's asset folder and the "Scene
// assets" with a node per pool), and on the right a toolbar, a virtualized grid or list of the
// current folder and a status line. `assets_model.jai` holds what the pane shows and does; this file
// builds the widgets, draws the tiles and routes the pointer and the keys to the model.

// The kinds of asset the browser lists.
Asset_Kind :: enum u8 {
    MESH;
    MATERIAL;
    TEXTURE;
    AUDIO;
    PREFAB;
}

// One asset of a pool, as the browser lists it.
Asset_Entry :: struct {
    kind: Asset_Kind;
    name: string;
    detail: string;
    index: u32;
    generation: u32;
    size: s64; // vertices, pixels, samples or bytes
}

add_entries :: (pool: *Pool($T), kind: Asset_Kind, out: *[..] Asset_Entry, describe: (*T) -> string, measure: (*T) -> s64) {
    for handle: handles(pool) {
        item := get(pool, handle);
        name := name_of(pool, handle);
        if !name.count name = tprint("#%", handle.index);

        array_add(out, .{ kind, name, describe(item), handle.index, handle.generation, measure(item) });
    }
}

// The assets of one kind, in pool order, with a short description each. In temporary storage.
asset_entries :: (game: *Game, kind: Asset_Kind) -> [..] Asset_Entry {
    out: [..] Asset_Entry;
    out.allocator = temp;

    if kind == {
        case .MESH;
            add_entries(*game.assets.meshes, kind, *out, (m: *Mesh) -> string {
                return tprint("% vertices, % triangles", m.vertices.count, m.indices.count / 3);
            }, (m: *Mesh) -> s64 {
                return m.vertices.count;
            });
        case .MATERIAL;
            add_entries(*game.assets.materials, kind, *out, (m: *Material) -> string {
                return tprint("color %, metallic %, roughness %", color_hex(.{ m.base_color.r, m.base_color.g, m.base_color.b, m.base_color.a }), m.metallic, m.roughness);
            }, (m: *Material) -> s64 {
                return 0;
            });
        case .TEXTURE;
            add_entries(*game.assets.textures, kind, *out, (t: *Texture) -> string {
                return tprint("% x %", t.width, t.height);
            }, (t: *Texture) -> s64 {
                return t.pixels.count;
            });
        case .AUDIO;
            add_entries(*game.assets.clips, kind, *out, (c: *Audio_Clip) -> string {
                return tprint("%s", duration(c));
            }, (c: *Audio_Clip) -> s64 {
                return c.samples.count * 4;
            });
        case .PREFAB;
            add_entries(*game.assets.prefabs, kind, *out, (p: *Prefab) -> string {
                return tprint("% bytes", p.text.count);
            }, (p: *Prefab) -> s64 {
                return p.text.count;
            });
    }

    return out;
}

// How many assets of every kind there are (to notice when the lists changed).
asset_total :: (game: *Game) -> s64 {
    return game.assets.meshes.live + game.assets.materials.live + game.assets.textures.live + game.assets.clips.live + game.assets.prefabs.live;
}

// Assigns an asset to the selected entity: a mesh or a material goes to its `Mesh_Renderer`.
// Returns false when it cannot be assigned.
assign_asset :: (ed: *Editor, entry: Asset_Entry) -> bool {
    e := selected_entity(ed);
    if !is_valid(e) || !has(*ed.game.world, e, Mesh_Renderer) return false;
    if entry.kind != .MESH && entry.kind != .MATERIAL return false;

    fields := struct_fields(type_info(Mesh_Renderer),, temp);
    field := find_field(fields, ifx entry.kind == .MESH then "mesh" else "material");

    value := Mesh_Handle.{ entry.index, entry.generation };

    return set_field_bytes(ed, component_target(e, component_id(Mesh_Renderer)), field.*, bytes_of(*value));
}

// --- Actions on the selection (shared by menus, keys and tests) ---

// Opens the selected item (what a double click does). A mesh or material of the scene assets goes
// to the selected entity's `Mesh_Renderer`.
browser_open_selected :: (ed: *Editor) -> Open_Result {
    item := browser_selected(ed);
    if !item return .NOTHING;

    if item.origin == .SCENE {
        entry := Asset_Entry.{ item.asset, item.name, item.detail, item.index, item.generation, item.size };
        if assign_asset(ed, entry) return .IMPORTED;
        return .NOTHING;
    }

    return browser_open(ed, copy_string(item.key,, temp));
}

// Starts renaming the selected item.
browser_rename_selected :: (ed: *Editor) {
    if ed.browser.selected.count browser_begin_rename(ed, copy_string(ed.browser.selected,, temp));
}

// Duplicates the selected item.
browser_duplicate_selected :: (ed: *Editor) -> bool {
    if !ed.browser.selected.count return false;
    return browser_duplicate(ed, copy_string(ed.browser.selected,, temp));
}

// Asks whether to delete the selected item.
browser_delete_selected :: (ed: *Editor) {
    item := browser_selected(ed);
    if !item || item.origin == .GROUP return;
    browser_ask_delete(ed, copy_string(item.key,, temp));
}

// Copies the selected item's path (or name) to the clipboard. Returns the text.
browser_copy_path :: (ed: *Editor) -> string {
    item := browser_selected(ed);
    if !item return "";

    text := ifx item.origin == .DISK then copy_string(Fs.join(ed.browser.root, item.path),, temp) else item.name;
    if ed.ui && ed.ui.hooks.clipboard_set ed.ui.hooks.clipboard_set(text);

    return text;
}

// --- Drawing helpers ---

// `color` with its alpha scaled by `amount`.
soft :: (color: Color, amount: float) -> Color {
    return .{ color.r, color.g, color.b, color.a * amount };
}

// `a` mixed with `b`: 0 is `a`, 1 is `b`.
blend :: (a: Color, b: Color, amount: float) -> Color {
    return a * (1 - amount) + b * amount;
}

// Draws one line of text with its middle at `middle`, and returns its width.
draw_text_middle :: (ui: *UI_State, x: float, middle: float, text: string, style: Text_Style) -> float {
    metrics := font_metrics(*ui.text, style.font, style.size);
    return draw_text(ui, x, middle - metrics.line_height / 2, text, style);
}

// The hover and selection background of a tile, a row or a tree node.
draw_item_background :: (ui: *UI_State, rect: UI_Rect, hovered: bool, selected: bool, focused: bool, radius: float) {
    t := theme();

    if selected {
        draw_rect(ui, rect, with_alpha(t.accent, ifx focused then 0.13 else 0.09), radius);
    } else if hovered {
        draw_rect(ui, rect, with_alpha(t.text, 0.04), radius);
    }
}

// A material's colour as a soft ball: the colour, a lighter top and a shade at the bottom.
draw_swatch :: (ui: *UI_State, rect: UI_Rect, color: Color) {
    size := min(rect.w, rect.h) * 0.62;
    ball := UI_Rect.{ rect.x + (rect.w - size) / 2, rect.y + (rect.h - size) / 2, size, size };

    draw_shadow(ui, ball, size / 2, size * 0.35, with_alpha(color, 0.35), 0, size * 0.1);
    draw_rect_gradient(ui, ball, blend(color, LINEAR_WHITE, 0.28), blend(color, LINEAR_BLACK, 0.25), 0, size / 2, 1, with_alpha(LINEAR_WHITE, 0.18));
}

// A clip as bars of its loudness.
draw_waveform :: (ui: *UI_State, rect: UI_Rect, clip: *Audio_Clip, color: Color) {
    area := inset(rect, 8);
    bars := max(cast(s64) (area.w / 4), 4);
    peaks := waveform_peaks(clip, bars);
    step := area.w / bars;
    middle := area.y + area.h / 2;

    for peak, index: peaks {
        height := max(peak * area.h * 0.9, 2);
        draw_rect(ui, .{ area.x + index * step + 0.5, middle - height / 2, max(step - 1.5, 1), height }, with_alpha(color, 0.5 + peak * 0.5), 1.5);
    }
}

// The picture, swatch, waveform or icon of an item inside `box`.
draw_visual :: (ed: *Editor, ui: *UI_State, box: UI_Rect, item: *Browser_Item, icon_scale: float) {
    visual := tile_visual(ed, item);
    color := file_type_color(item.type);

    if visual == {
        case .PICTURE;
            picture := thumbnail_for(ed, item.asset, item.index, item.generation);
            if picture && picture.ready draw_image(ui, inset(box, 2), picture.image, picture.serial);
        case .SWATCH;
            draw_swatch(ui, box, material_swatch(ed.game, item));
        case .WAVEFORM;
            clip := get(*ed.game.assets.clips, Audio_Handle.{ item.index, item.generation });
            if clip draw_waveform(ui, box, clip, color);
        case .ICON;
            draw_icon(ui, file_type_icon(item.type), inset(box, box.w * (1 - icon_scale) / 2), color);
    }
}

// --- Tiles ---

GRID_GAP :: 8.0;
LABEL_HEIGHT :: 22.0;
BROWSER_ROW_HEIGHT :: 24.0;

// What a tile or a row knows about its item.
Tile_Data :: struct {
    ed: *Editor;
    item_index: s64; // into the browser's `items`; the pane builds again when the listing changes
}

tile_item :: (data: *Tile_Data) -> *Browser_Item {
    b := *data.ed.browser;
    if data.item_index < 0 || data.item_index >= b.items.count return null;
    return *b.items[data.item_index];
}

tile_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Tile_Data) node.paint_data;
    ed := data.ed;
    b := *ed.browser;

    if b.sel_signal get(b.sel_signal);
    if b.thumb_signal get(b.thumb_signal);

    item := tile_item(data);
    if !item return;

    t := theme();
    interaction := interaction_of(node);
    selected := b.selected == item.key;
    r := node.rect;

    draw_item_background(ui, r, interaction.hovered, selected, browser_has_focus(ed), 8);

    box := UI_Rect.{ r.x + 4, r.y + 4, r.w - 8, r.w - 8 };
    lift := interaction.hovered || selected;

    if lift draw_shadow(ui, box, 6, 10, soft(t.shadow, 0.5), 0, 3);

    draw_rect(ui, box, with_alpha(t.text, ifx lift then 0.07 else 0.045), 6);
    draw_visual(ed, ui, box, item, ifx item.type == .FOLDER then 0.62 else 0.5);

    badge := item_badge(item.*);

    if badge.count {
        style := Text_Style.{ font = .SANS, size = theme().font_size - 4, color = t.text_muted };
        width := text_width(*ui.text, badge, style) + 8;
        pill := UI_Rect.{ box.x + box.w - width - 4, box.y + box.h - 15, width, 12 };

        draw_rect(ui, pill, soft(t.background, 0.85), 4);
        draw_text_middle(ui, pill.x + 4, pill.y + pill.h / 2, badge, style);
    }

    if item.linked draw_rect(ui, .{ box.x + 5, box.y + 5, 6, 6 }, t.success, 3);

    style := Text_Style.{ font = .SANS, size = t.font_size - 1, color = ifx selected then t.text else with_alpha(t.text, 0.9) };
    name := elide(ui, item.name, style, r.w - 8);
    width := text_width(*ui.text, name, style);

    draw_text_middle(ui, r.x + (r.w - width) / 2, box.y + box.h + 12, name, style);
}

list_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Tile_Data) node.paint_data;
    ed := data.ed;
    b := *ed.browser;

    if b.sel_signal get(b.sel_signal);
    if b.thumb_signal get(b.thumb_signal);

    item := tile_item(data);
    if !item return;

    t := theme();
    interaction := interaction_of(node);
    selected := b.selected == item.key;
    r := node.rect;
    row := UI_Rect.{ r.x + 2, r.y + 1, r.w - 4, r.h - 2 };

    draw_item_background(ui, row, interaction.hovered, selected, browser_has_focus(ed), 4);

    middle := r.y + r.h / 2;
    icon_rect := UI_Rect.{ r.x + 8, middle - 8, 16, 16 };
    visual := tile_visual(ed, item);

    if visual == .PICTURE {
        picture := thumbnail_for(ed, item.asset, item.index, item.generation);
        if picture && picture.ready draw_image(ui, icon_rect, picture.image, picture.serial);
    } else if visual == .SWATCH {
        draw_swatch(ui, inset(icon_rect, -3), material_swatch(ed.game, item));
    } else {
        draw_icon(ui, file_type_icon(item.type), icon_rect, file_type_color(item.type));
    }

    size_width := 70.0;
    type_width := 90.0;
    style := Text_Style.{ font = .SANS, size = t.font_size, color = t.text };
    muted := Text_Style.{ font = .SANS, size = t.font_size - 1, color = t.text_muted };

    name_room := r.w - 32 - size_width - type_width - 16;

    draw_text_middle(ui, r.x + 32, middle, elide(ui, item.name, style, max(name_room, 40)), style);

    if r.w > 300 {
        type_name := ifx item.origin == .SCENE then asset_kind_name(item.asset) else file_type_name(item.type);

        draw_text_middle(ui, r.x + r.w - size_width - type_width - 8, middle, type_name, muted);

        size := ifx item.type != .FOLDER && item.origin == .DISK then format_size(item.size) else "";

        if size.count {
            width := text_width(*ui.text, size, muted);
            draw_text_middle(ui, r.x + r.w - 12 - width, middle, size, muted);
        }
    }
}

tile_click :: (data: *Tile_Data) {
    item := tile_item(data);
    if !item return;

    browser_select_key(data.ed, copy_string(item.key,, temp));
}

tile_double_click :: (data: *Tile_Data) {
    item := tile_item(data);
    if !item return;

    browser_select_key(data.ed, copy_string(item.key,, temp));
    browser_open_selected(data.ed);
}

tile_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    tile := cast(*Tile_Data) data;

    if event.kind == .MOUSE_DOWN && event.button == .RIGHT {
        item := tile_item(tile);
        if !item return;

        browser_select_key(tile.ed, copy_string(item.key,, temp));
        show_item_menu(tile.ed);
    }
}

// Moves a file dropped on a folder tile into that folder.
tile_drop :: (data: *Tile_Data, payload: *Drag_Payload, info: Drop_Info) {
    item := tile_item(data);
    if !item || item.origin != .DISK || item.type != .FOLDER return;

    browser_move_into(data.ed, copy_string(payload_path(payload),, temp), copy_string(item.path,, temp));
}

// A tile (or a list row) for the item at a place of the shown list.
item_node :: (ed: *Editor, position: s64) {
    b := *ed.browser;
    item := browser_item(ed, position);

    if !item return;

    list := b.list_mode;
    width := ifx list then 0.0 else b.tile_size;
    height := ifx list then BROWSER_ROW_HEIGHT else b.tile_size + LABEL_HEIGHT;

    if b.renaming == item.key {
        rename_node(ed, item, width, height);
        return;
    }

    data := scoped_new(Tile_Data);
    data.ed = ed;
    data.item_index = b.view[position];

    node := widget(.LEAF, .CUSTOM, .{ width = width, height = height });
    node.pointer = true;
    node.all_buttons = true;
    node.paint = ifx list then list_paint else tile_paint;
    node.paint_data = data;
    node.on_input = .{ tile_input, data };
    node.on_click = handler(data, tile_click);
    node.on_double_click = handler(data, tile_double_click);
    set_label(node, item.name);

    tip := ifx item.origin == .DISK && item.type != .FOLDER then tprint("%\n% - %", item.name, file_type_name(item.type), format_size(item.size)) else tprint("%\n%", item.name, item.detail);

    tooltip(node, tip);

    if item.origin != .GROUP {
        payload := browser_payload(ed, item);
        drag_source(node, payload.kind, payload.label, payload.id, payload.data);
    }

    if item.type == .FOLDER && item.origin == .DISK {
        drop_target(node, "file", drop_handler(data, tile_drop));
    }
}

browser_rename_submit :: (ed: *Editor) {
    browser_commit_rename(ed);
}

// The field that replaces a name while it is renamed.
rename_node :: (ed: *Editor, item: *Browser_Item, width: float, height: float) {
    b := *ed.browser;

    if width > 0 {
        for column(.{ width = width, height = height, padding = 4, gap = 6, align = .CENTER }) {
            icon(file_type_icon(item.type), .{ size = width * 0.4, color = file_type_color(item.type) });
            field := text_field(*b.rename_edit, .{ on_submit = handler(ed, browser_rename_submit) });
            focus_node(ed.ui, field);
        }
    } else {
        for row(.{ height = height, padding_x = 8, gap = 8, align = .CENTER }) {
            icon(file_type_icon(item.type), .{ size = theme().control_size, color = file_type_color(item.type) });
            field := text_field(*b.rename_edit, .{ on_submit = handler(ed, browser_rename_submit) });
            focus_node(ed.ui, field);
        }
    }
}

// --- Context menus ---

// A newly created item starts with its name in a field.
begin_rename_new :: (ed: *Editor) {
    browser_rename_selected(ed);
}

// The Create submenu. In temporary storage.
create_menu :: (ed: *Editor) -> [] Menu_Entry {
    items: [..] Menu_Entry;
    items.allocator = temp;

    array_add(*items, .{ label = "Folder", icon = .FOLDER, on_select = handler(ed, (ed: *Editor) {
        browser_create_folder(ed);
        begin_rename_new(ed);
    }) });
    array_add(*items, .{ label = "Material", icon = .MATERIAL, on_select = handler(ed, (ed: *Editor) {
        browser_create_material(ed);
        begin_rename_new(ed);
    }) });
    array_add(*items, .{ label = "Scene", icon = .SCENE, on_select = handler(ed, (ed: *Editor) {
        browser_create_scene(ed);
        begin_rename_new(ed);
    }) });
    array_add(*items, .{ label = "Script", icon = .SCRIPT, on_select = handler(ed, (ed: *Editor) {
        browser_create_script(ed);
        begin_rename_new(ed);
    }) });

    return items;
}

// The right-click menu of the selected item.
show_item_menu :: (ed: *Editor) {
    if !ed.ui return;

    item := browser_selected(ed);
    if !item return;

    group := item.origin == .GROUP;
    copyable := item.origin == .DISK || (item.origin == .SCENE && item.asset == .MATERIAL);
    items: [..] Menu_Entry;
    items.allocator = temp;

    array_add(*items, .{ label = "Open", icon = .EXTERNAL_LINK, shortcut = "Enter", on_select = handler(ed, (ed: *Editor) {
        browser_open_selected(ed);
    }) });
    array_add(*items, .{ label = "Copy path", icon = .COPY, enabled = !group, on_select = handler(ed, (ed: *Editor) {
        browser_copy_path(ed);
    }) });
    array_add(*items, menu_separator());
    array_add(*items, .{ label = "Rename", icon = .MORE_HORIZONTAL, shortcut = "F2", enabled = !group, on_select = handler(ed, (ed: *Editor) {
        browser_rename_selected(ed);
    }) });
    array_add(*items, .{ label = "Duplicate", icon = .COPY, shortcut = "Ctrl+D", enabled = copyable, on_select = handler(ed, (ed: *Editor) {
        browser_duplicate_selected(ed);
    }) });
    array_add(*items, .{ label = "Delete", icon = .TRASH, shortcut = "Del", enabled = !group, on_select = handler(ed, (ed: *Editor) {
        browser_delete_selected(ed);
    }) });
    array_add(*items, menu_separator());
    array_add(*items, .{ label = "Create", icon = .PLUS, submenu = create_menu(ed) });
    array_add(*items, .{ label = "Refresh", icon = .REFRESH, shortcut = "F5", on_select = handler(ed, (ed: *Editor) {
        browser_refresh(ed);
    }) });

    context_menu(ed.ui, items, .{ min_width = 190 });
}

// The right-click menu of the empty part of the grid.
show_background_menu :: (ed: *Editor) {
    if !ed.ui return;

    items: [..] Menu_Entry;
    items.allocator = temp;

    array_add(*items, .{ label = "Create", icon = .PLUS, submenu = create_menu(ed) });
    array_add(*items, .{ label = "Refresh", icon = .REFRESH, shortcut = "F5", on_select = handler(ed, (ed: *Editor) {
        browser_refresh(ed);
    }) });
    context_menu(ed.ui, items, .{ min_width = 170 });
}

// --- The grid ---

// How many tiles fit across a width of the grid.
grid_columns :: (width: float, tile_size: float) -> s32 {
    return max(cast(s32) ((width - 16 + GRID_GAP) / (tile_size + GRID_GAP)), 1);
}

// How many rows the grid or the list has.
grid_row_count :: (b: *Asset_Browser) -> int {
    if !b.view.count return 1;
    if b.list_mode return b.view.count;
    return (b.view.count + b.columns - 1) / b.columns;
}

grid_row :: (ed: *Editor, item: *Each_Item) {
    b := *ed.browser;
    row_index := peek(item.index);

    if !b.view.count {
        if contents(*b.search).count {
            empty_note("No assets match");
            return;
        }

        actions: [4] Empty_Action = .[
            .{ label = "New Folder", icon = .FOLDER, on_select = handler(ed, (ed: *Editor) {
                browser_create_folder(ed);
                begin_rename_new(ed);
            }) },
            .{ label = "New Material", icon = .MATERIAL, on_select = handler(ed, (ed: *Editor) {
                browser_create_material(ed);
                begin_rename_new(ed);
            }) },
            .{ label = "New Scene", icon = .SCENE, on_select = handler(ed, (ed: *Editor) {
                browser_create_scene(ed);
                begin_rename_new(ed);
            }) },
            .{ label = "New Script", icon = .SCRIPT, on_select = handler(ed, (ed: *Editor) {
                browser_create_script(ed);
                begin_rename_new(ed);
            }) }
        ];

        empty_state("Nothing here yet, how about:", actions, .{ icon = .FOLDER });
        return;
    }

    if b.list_mode {
        item_node(ed, row_index);
        return;
    }

    for row(.{ gap = GRID_GAP, padding_x = 8, padding_y = 4 }) {
        for column: 0..b.columns - 1 {
            position := row_index * b.columns + column;
            if position < b.view.count item_node(ed, position);
        }
    }
}

Grid_Token :: struct {
    b: *Asset_Browser;
    node: *Node;
}

grid_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    ed := cast(*Editor) data;
    b := *ed.browser;

    if event.kind == .MOUSE_DOWN && event.button == .RIGHT {
        browser_select_key(ed, "");
        show_background_menu(ed);
        return;
    }

    if event.kind == .MOUSE_DOWN && event.button == .LEFT {
        browser_select_key(ed, "");
        return;
    }

    if event.kind != .KEY || b.renaming.count return;

    step := ifx b.list_mode then 1 else b.columns;

    if event.key == {
        case .ARROW_LEFT; browser_move_selection(ed, -1);
        case .ARROW_RIGHT; browser_move_selection(ed, 1);
        case .ARROW_UP; browser_move_selection(ed, -step);
        case .ARROW_DOWN; browser_move_selection(ed, step);
        case .ENTER; browser_open_selected(ed);
        case .F2; browser_rename_selected(ed);
        case .F5; browser_refresh(ed);
        case .DELETE; browser_delete_selected(ed);
        case .BACKSPACE; browser_up(ed);
        case .ESCAPE; browser_select_key(ed, "");
        case .HOME; browser_select(ed, 0);
        case .END; browser_select(ed, b.view.count - 1);
        case;
            if primary_held(event.mods) && cast(u32) event.key == #char "D" browser_duplicate_selected(ed);

            return;
    }

    position := browser_selected_position(ed);
    if position >= 0 scroll_to_index(node, ifx b.list_mode then position else position / b.columns);
}

// Builds the grid or the list. It is built again (and so starts at the top) when the tile size or
// the view mode changes.
grid_body :: (ed: *Editor) {
    b := *ed.browser;
    row_height := ifx b.list_mode then BROWSER_ROW_HEIGHT else b.tile_size + LABEL_HEIGHT + 8;

    list := virtual_list(ed, (ed: *Editor) -> int {
        if ed.browser.rev_signal get(ed.browser.rev_signal);
        return grid_row_count(*ed.browser);
    }, (ed: *Editor, index: int) -> u64 {
        return (cast(u64) ed.browser.rev << 32) | cast(u64) index;
    }, (ed: *Editor, item: *Each_Item) {
        grid_row(ed, item);
    }, .{ row_height = row_height, overscan = 2, style = .{ grow = 1 } });

    list.focusable = true;
    list.pointer = true;
    list.all_buttons = true;
    list.on_input = .{ grid_input, ed };
    set_label(list, "assets");

    token := scoped_new(Grid_Token);
    token.b = b;
    token.node = list;
    b.grid = list;
    b.focus_node = list;

    on_cleanup(token, (token: *Grid_Token) {
        if token.b.grid == token.node {
            token.b.grid = null;
            token.b.focus_node = null;
        }
    });
}

// Keeps the number of columns right for the grid's width (the frame calls this).
grid_sync :: (ed: *Editor) {
    b := *ed.browser;

    if b.split_node {
        compact := b.split_node.rect.w > 0 && b.split_node.rect.w < COMPACT_WIDTH;

        if compact != b.compact {
            b.compact = compact;
            browser_layout_changed(ed);
        }
    }

    if !b.grid || b.list_mode return;

    columns := grid_columns(b.grid.rect.w, b.tile_size);

    if columns != b.columns {
        b.columns = columns;
        browser_changed(ed);
    }
}

// --- The tree ---

Tree_Data :: struct {
    ed: *Editor;
    index: s64;
}

tree_node_of :: (data: *Tree_Data) -> *Tree_Node {
    b := *data.ed.browser;
    if data.index < 0 || data.index >= b.tree.count return null;
    return *b.tree[data.index];
}

// What a click on a tree row does: a chevron opens or closes the node; the rest of the row shows it in the listing.
tree_click :: (ed: *Editor, index: s64, in_chevron: bool) {
    b := *ed.browser;

    if index < 0 || index >= b.tree.count return;

    entry := *b.tree[index];

    // Copies first: the listing and the tree are rebuilt by what follows.
    path := copy_string(entry.path,, temp);
    key := copy_string(entry.key,, temp);
    scene := entry.scene;
    group := entry.group;
    expanded := entry.expanded;

    if in_chevron {
        set_expanded_path(b, key, !expanded);
        browser_changed(ed);
        return;
    }

    if scene {
        browser_navigate_scene(ed, group);
        if group < 0 set_expanded_path(b, "scene:", true);
    } else {
        browser_navigate(ed, path);
        set_expanded_path(b, path, true);
    }

    browser_changed(ed);
}

tree_drop :: (data: *Tree_Data, payload: *Drag_Payload, info: Drop_Info) {
    entry := tree_node_of(data);
    if !entry || entry.scene return;

    browser_move_into(data.ed, copy_string(payload_path(payload),, temp), copy_string(entry.path,, temp));
}

// The asset folder tree, as `tree_view` shows it: one row for each node of the browser's tree. A row's key holds the
// tree's revision and its index, so every change to the browser builds the rows again.
asset_tree_model :: (ed: *Editor) -> Tree_Model {
    model := Tree_Model.{ data = ed };

    model.count = (data: *void) -> int {
        ed := cast(*Editor) data;

        if ed.browser.rev_signal get(ed.browser.rev_signal);

        return browser_tree_cached(ed).count;
    };

    model.item = (data: *void, index: int) -> Tree_Item {
        ed := cast(*Editor) data;
        browser_tree_cached(ed);

        entry := tree_entry(ed, index);

        return .{ key = (cast(u64) ed.browser.rev << 32) | cast(u64) index, label = entry.label, depth = entry.depth, icon = entry.icon, icon_color = entry.color, expandable = entry.has_children };
    };

    model.selected = (data: *void, key: u64) -> bool {
        ed := cast(*Editor) data;
        b := *ed.browser;

        if b.sel_signal get(b.sel_signal);

        return tree_entry(ed, cast(s64) (key & 0xffffffff)).current;
    };

    model.expanded = (data: *void, key: u64) -> bool {
        ed := cast(*Editor) data;

        if ed.browser.rev_signal get(ed.browser.rev_signal);

        return tree_entry(ed, cast(s64) (key & 0xffffffff)).expanded;
    };

    model.activate = (data: *void, key: u64, on_chevron: bool) {
        tree_click(cast(*Editor) data, cast(s64) (key & 0xffffffff), on_chevron);
    };

    model.decorate = (data: *void, key: u64, row: *Node) {
        ed := cast(*Editor) data;
        entry := tree_entry(ed, cast(s64) (key & 0xffffffff));

        if entry.scene return;

        drop := scoped_new(Tree_Data);
        drop.ed = ed;
        drop.index = cast(s64) (key & 0xffffffff);

        drop_target(row, "file", drop_handler(drop, tree_drop));
    };

    return model;
}

// The browser's tree node at `index`; a blank one when the tree changed under a row that is going away.
tree_entry :: (ed: *Editor, index: s64) -> Tree_Node {
    b := *ed.browser;

    if index < 0 || index >= b.tree.count return .{};

    return b.tree[index];
}

asset_tree :: (ed: *Editor) {
    t := theme();

    style := Node_Style.{ grow = 1, background = with_alpha(t.text, 0.02), radius = t.radius, clip = true };

    for column(style) {
        tree_view(asset_tree_model(ed), .{ grow = 1, padding_y = 4 });
    }
}

// --- Toolbar ---

Crumb_Data :: struct {
    ed: *Editor;
    crumb: Crumb;
}

crumb_click :: (data: *Crumb_Data) {
    if data.crumb.scene browser_navigate_scene(data.ed, data.crumb.group);
    else browser_navigate(data.ed, copy_string(data.crumb.folder,, temp));
}

// The path above the listing: a button per part.
breadcrumbs :: (ed: *Editor) {
    crumbs := browser_crumbs(ed);

    for row(.{ gap = 2, align = .CENTER }) {
        for crumb, index: crumbs {
            if index > 0 icon(.CHEVRON_RIGHT, .{ size = theme().icon_size - 1, muted = true });

            data := scoped_new(Crumb_Data);
            data.ed = ed;
            data.crumb = crumb;
            data.crumb.label = copy_string(crumb.label);
            data.crumb.folder = copy_string(crumb.folder);

            on_cleanup(data, (data: *Crumb_Data) {
                Basic.free(data.crumb.label.data);
                Basic.free(data.crumb.folder.data);
            });

            button(crumb.label, .{ variant = .SUBTLE, on_click = handler(data, crumb_click) });
        }
    }
}

Choice_Data :: struct {
    ed: *Editor;
    value: *Signal(int);
    size: *Signal(float);
}

size_chosen :: (data: *Choice_Data) {
    browser_set_tile_size(data.ed, peek(data.size));
}

search_changed :: (ed: *Editor) {
    browser_refresh(ed);
}

filter_chosen :: (data: *Choice_Data) {
    browser_set_type_filter(data.ed, cast(s32) peek(data.value));
}

sort_chosen :: (data: *Choice_Data) {
    browser_set_sort(data.ed, cast(Sort_Mode) peek(data.value), false);
}

TILE_MIN :: 56.0;
TILE_MAX :: 160.0;

// Sets the tile size (56 to 160 points) and builds the grid again.
browser_set_tile_size :: (ed: *Editor, size: float) {
    b := *ed.browser;
    b.tile_size = clamp(size, TILE_MIN, TILE_MAX);
    b.columns = grid_columns(ifx b.grid then b.grid.rect.w else 400, b.tile_size);
    browser_layout_changed(ed);
    browser_changed(ed);
}

// Switches between the grid and the list.
browser_set_list_mode :: (ed: *Editor, list: bool) {
    if list == ed.browser.list_mode return;

    ed.browser.list_mode = list;
    browser_layout_changed(ed);
    browser_changed(ed);
}

// The two-part switch between the grid and the list.
view_toggle :: (ed: *Editor) {
    node := widget(.LEAF, .CUSTOM, .{ width = 56, height = 22 });
    node.pointer = true;
    node.paint_data = ed;
    set_label(node, "view mode");
    tooltip(node, "Grid or list");

    node.paint = (ui: *UI_State, node: *Node) {
        ed := cast(*Editor) node.paint_data;
        if ed.browser.layout_signal get(ed.browser.layout_signal);

        t := theme();
        r := node.rect;
        list := ed.browser.list_mode;

        draw_rect(ui, r, with_alpha(t.text, 0.05), 6);

        active := UI_Rect.{ r.x + 2 + ifx list then r.w / 2 - 2 else 0, r.y + 2, r.w / 2 - 2, r.h - 4 };

        draw_rect(ui, active, with_alpha(t.text, 0.12), 4);

        draw_icon(ui, .GRID, .{ r.x + 6, r.y + 3, 16, 16 }, ifx !list then t.text else t.text_muted);

        x := r.x + r.w / 2 + 7;
        color := ifx list then t.text else t.text_muted;

        for 0..2 {
            y := r.y + 5.5 + it * 4.5;
            draw_rect(ui, .{ x, y, 2, 2 }, color, 1);
            draw_rect(ui, .{ x + 4, y, 8, 2 }, color, 1);
        }
    };

    node.on_click = handler(ed, (ed: *Editor) {
        node := ed.ui.hover;
        if !node return;

        browser_set_list_mode(ed, ed.ui.input.mouse_x >= node.rect.x + node.rect.w / 2);
    });
}

create_pressed :: (ed: *Editor) {
    if !ed.ui return;

    anchor := ifx ed.ui.hover then ed.ui.hover.rect else UI_Rect.{ ed.ui.input.mouse_x, ed.ui.input.mouse_y, 0, 0 };
    open_menu(ed.ui, create_menu(ed), anchor, .{ min_width = 150 });
}

// The width under which the toolbar takes two rows.
COMPACT_WIDTH :: 620.0;

// The path, the search box, the view switch and the Create and Refresh buttons.
toolbar_main :: (ed: *Editor, compact: bool) {
    b := *ed.browser;

    for row(.{ gap = 6, align = .CENTER }) {
        button("", .{ icon = .ARROW_UP, variant = .SUBTLE, tooltip = "Up one folder", on_click = handler(ed, (ed: *Editor) {
            browser_up(ed);
        }) });

        each(ed, (ed: *Editor) -> int {
            if ed.browser.rev_signal get(ed.browser.rev_signal);
            return 1;
        }, (ed: *Editor, index: int) -> u64 {
            return cast(u64) ed.browser.rev;
        }, (ed: *Editor, item: *Each_Item) {
            breadcrumbs(ed);
        });

        spacer();

        icon(.SEARCH, .{ size = theme().icon_size + 1, muted = true });

        for column(.{ width = ifx compact then 110.0 else 150.0 }) {
            text_field(*b.search, .{ placeholder = "Search", grow = 0, on_change = handler(ed, search_changed) });
        }

        if !compact toolbar_options(ed);

        view_toggle(ed);
        button("", .{ icon = .PLUS, variant = .SUBTLE, tooltip = "Create", on_click = handler(ed, create_pressed) });
        button("", .{ icon = .REFRESH, variant = .SUBTLE, tooltip = "Refresh (F5)", on_click = handler(ed, (ed: *Editor) {
            browser_refresh(ed);
        }) });
    }
}

// The type filter, the sort order and the tile size.
toolbar_options :: (ed: *Editor) {
    b := *ed.browser;

    filter := scoped_new(Choice_Data);
    filter.ed = ed;
    filter.value = signal(cast(int) b.type_filter);
    dropdown(TYPE_FILTERS, filter.value, .{ width = 104, on_change = handler(filter, filter_chosen) });

    sort := scoped_new(Choice_Data);
    sort.ed = ed;
    sort.value = signal(cast(int) b.sort);
    dropdown(SORT_NAMES, sort.value, .{ width = 84, on_change = handler(sort, sort_chosen) });

    button("", .{ icon = .SORT, variant = .SUBTLE, tooltip = "Reverse the sort order", on_click = handler(ed, (ed: *Editor) {
        ed.browser.descending = !ed.browser.descending;
        browser_rebuild_view(ed);
        browser_changed(ed);
    }) });

    size := scoped_new(Choice_Data);
    size.ed = ed;
    size.size = signal(b.tile_size);
    tooltip(slider(size.size, .{ min = TILE_MIN, max = TILE_MAX, step = 4, width = 84, on_change = handler(size, size_chosen) }), "Tile size");
}

asset_toolbar :: (ed: *Editor) {
    each(ed, (ed: *Editor) -> int {
        if ed.browser.layout_signal get(ed.browser.layout_signal);
        return 1;
    }, (ed: *Editor, index: int) -> u64 {
        return cast(u64) (ifx ed.browser.compact then 1 else 0);
    }, (ed: *Editor, item: *Each_Item) {
        compact := ed.browser.compact;

        for column(.{ gap = 4 }) {
            toolbar_main(ed, compact);

            if compact {
                for row(.{ gap = 6, align = .CENTER, justify = .END }) {
                    toolbar_options(ed);
                }
            }
        }
    });
}

// --- The question ---

confirm_closed :: (ed: *Editor) {
    browser_cancel(ed);
}

confirm_build :: (ed: *Editor) {
    t := theme();
    delete := ed.browser.pending == .DELETE;

    card := Node_Style.{ width = 340, padding = 16, gap = 12, background = t.surface_overlay, radius = t.radius_large, border = 1, border_color = t.outline_strong,
                         shadow = .{ color = t.shadow, blur = 32, offset_y = 12 } };

    for column(card) {
        for row(.{ gap = 10, align = .CENTER }) {
            icon(ifx delete then Icon.TRASH else Icon.SCENE, .{ size = 20, color = ifx delete then t.error else t.accent });
            label(browser_question(ed), .{ size = t.font_size + 1 });
        }

        label(ifx delete then "This cannot be undone." else "Changes to the open scene are lost.", .{ muted = true, size = t.font_size - 1 });

        for row(.{ gap = 8, justify = .END }) {
            button("Cancel", .{ variant = .SUBTLE, on_click = handler(ed, (ed: *Editor) {
                browser_cancel(ed);
            }) });
            button(ifx delete then "Delete" else "Load", .{ variant = .PRIMARY, on_click = handler(ed, (ed: *Editor) {
                browser_confirm(ed);
            }) });
        }
    }
}

// Opens the question while one is pending and closes it when it is not (the frame calls this).
confirm_sync :: (ed: *Editor) {
    b := *ed.browser;

    if !ed.ui return;

    open := is_open(b.confirm);

    if b.pending != .NONE && !open {
        scrim := Node_Style.{ background = with_alpha(LINEAR_BLACK, 0.45), align = .CENTER, justify = .CENTER };
        b.confirm = popup(ed.ui, .{ 0, 0, ed.ui.size.x, ed.ui.size.y }, ed, confirm_build, .{ placement = .FILL, style = scrim, on_close = handler(ed, confirm_closed) });
    } else if b.pending == .NONE && open {
        close_popup(b.confirm);
    }
}

// --- The pane ---

asset_content :: (ed: *Editor) {
    t := theme();

    card := Node_Style.{ grow = 1, radius = t.radius, clip = true };

    for column(card) {
        each(ed, (ed: *Editor) -> int {
            if ed.browser.layout_signal get(ed.browser.layout_signal);
            return 1;
        }, (ed: *Editor, index: int) -> u64 {
            return (cast(u64) (ifx ed.browser.list_mode then 1 else 0) << 32) | cast(u64) ed.browser.tile_size;
        }, (ed: *Editor, item: *Each_Item) {
            grid_body(ed);
        });
    }
}

asset_status :: (ed: *Editor) {
    for row(.{ gap = 8, padding_x = 4, align = .CENTER }) {
        label(ed, (ed: *Editor) -> string {
            if ed.browser.sel_signal get(ed.browser.sel_signal);
            if ed.browser.rev_signal get(ed.browser.rev_signal);
            if ed.browser.message.count && !ed.browser.selected.count return ed.browser.message;
            return browser_status(ed);
        }, .{ muted = true, size = theme().font_size - 1 });
    }
}

Pane_Token :: struct {
    b: *Asset_Browser;
    rev: *Signal(int);
    node: *Node;
}

// Builds the asset browser.
build_assets_pane :: (ed: *Editor) {
    browser_init(ed);
    b := *ed.browser;

    b.rev_signal = signal(b.rev);
    b.sel_signal = signal(b.sel_rev);
    b.layout_signal = signal(b.layout_rev);
    b.thumb_signal = signal(cast(int) b.thumb_serial);
    b.split = signal(cast(float) 180);

    token := scoped_new(Pane_Token);
    token.b = b;
    token.rev = b.rev_signal;

    on_cleanup(token, (token: *Pane_Token) {
        b := token.b;

        if b.rev_signal == token.rev {
            b.rev_signal = null;
            b.sel_signal = null;
            b.layout_signal = null;
            b.thumb_signal = null;
            b.split = null;
            if b.split_node == token.node b.split_node = null;
        }
    });

    for column(.{ grow = 1, gap = 6, padding = 8 }) {
        asset_toolbar(ed);

        halves := split(.HORIZONTAL, b.split, .{ min = 120, max = 360 });

        b.split_node = halves.node;
        token.node = halves.node;

        for pane: halves {
            if pane == 0 asset_tree(ed);
            else asset_content(ed);
        }

        asset_status(ed);
    }
}
