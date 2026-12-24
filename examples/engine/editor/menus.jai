// The menu bar (File, Edit, Entity, Component, Window, Help), the create menu, the entity context
// menu, and opening and saving scene files.

// --- Scene files ---

// Replaces the scene with an empty one. The history and the selection are cleared.
editor_new_scene :: (ed: *Editor) {
    if is_playing(ed) editor_stop(ed);

    clear(*ed.game.world);
    reset_after_load(ed);
    set_scene_path(ed, "");
    log("New scene");
    fire_scene_hook(ed, .SCENE_OPENED, "");
}

// The menus' and keys' ways to leave the open scene: they ask first when it has unsaved changes.
ask_new_scene :: (ed: *Editor) {
    if scene_is_dirty(ed) browser_ask(ed, .NEW_SCENE);
    else editor_new_scene(ed);
}

ask_open_scene :: (ed: *Editor, path: string) {
    if scene_is_dirty(ed) browser_ask(ed, .OPEN_SCENE, path);
    else editor_open_scene(ed, path);
}

// The user closes the window: whether it may go now.
ask_close :: (ed: *Editor, ui: *UI_State, window: Window_Id) -> bool {
    if !scene_is_dirty(ed) return true;

    browser_ask(ed, .CLOSE_EDITOR);

    return false;
}

// Replaces the scene with the one in a file. Returns false, and leaves the scene, the history and a running game as
// they were, when the file cannot be read or parsed.
editor_open_scene :: (ed: *Editor, path: string) -> bool {
    return open_scene_file(ed, path).ok;
}

// What every way to open a scene file runs. The result says why it failed, or how many warnings there were.
open_scene_file :: (ed: *Editor, path: string) -> Scene_Load {
    text, read := read_entire_file(path);

    if !read {
        log("Cannot read the scene %", path, level = .ERROR);
        return .{ error = "the file cannot be read" };
    }

    defer Basic.free(text.data);

    // Nothing is touched until the whole file is known to be good: loading the old scene again would give its entities
    // new handles, which the history and the selection do not know.
    scene, error := parse_scene(text);

    if error.count {
        log("Cannot open the scene %: %", path, error, level = .ERROR);
        return .{ error = error };
    }

    defer free(*scene);

    if is_playing(ed) editor_stop(ed);

    clear(*ed.game.world);
    loaded := load_scene(ed.game, *scene);

    reset_after_load(ed);
    set_scene_path(ed, path);
    if loaded.warnings log("Opened % with % warnings", path, loaded.warnings, level = .WARNING);
    else log("Opened %", path);

    fire_scene_hook(ed, .SCENE_OPENED, path);

    return loaded;
}

// Writes the scene to a file and remembers the path. While playing that is the scene from before Play, which Stop
// brings back, and not what the game has made of it. Returns false when it cannot be written.
editor_save_scene :: (ed: *Editor, path: string) -> bool {
    if !path.count return false;

    written: bool;

    if ed.has_snapshot {
        written = write_entire_file(path, ed.snapshot);
    } else {
        preview := timeline_suspend_preview(ed);
        written = save_scene(*ed.game.world, *ed.game.assets, path);
        timeline_resume_preview(ed, preview);
    }

    if !written {
        log("Cannot write the scene %", path, level = .ERROR);
        return false;
    }

    set_scene_path(ed, path);
    ed.saved_step = scene_step(ed);
    log("Saved %", path);
    fire_scene_hook(ed, .SCENE_SAVED, path);

    return true;
}

// Whether the scene changed since it was last opened or saved.
scene_is_dirty :: (ed: *Editor) -> bool {
    return scene_step(ed) != ed.saved_step;
}

set_scene_path :: (ed: *Editor, path: string) {
    if ed.scene_path.data == path.data return;
    Basic.free(ed.scene_path.data);
    ed.scene_path = copy_string(path);
}

reset_after_load :: (ed: *Editor) {
    clear_undo(ed);
    ed.saved_step = scene_step(ed);
    ed.selection.count = 0;
    ed.primary = NO_ENTITY;
    ed.selection_rev += 1;
    ed.collapsed.count = 0;
    ed.renaming = NO_ENTITY;
    after_scene_change(ed, true);
}

// Saves to the scene's own path, or asks for one.
save_scene_clicked :: (ed: *Editor) {
    if ed.scene_path.count editor_save_scene(ed, ed.scene_path);
    else ask_path(ed, .SAVE_SCENE);
}

// --- Asking for a path ---

Path_Action :: enum u8 {
    OPEN_SCENE;
    SAVE_SCENE;
    SAVE_PREFAB;
}

// Opens a small popup under the menu bar with a path field; Enter runs the action.
ask_path :: (ed: *Editor, action: Path_Action) {
    if !ed.ui return;

    ed.path_action = action;
    default := ed.scene_path;
    if !default.count default = ifx action == .SAVE_PREFAB then "new.prefab" else "scene.json";
    if action == .SAVE_PREFAB && is_valid(ed.primary) default = tprint("%.prefab", display_name(*ed.game.world, ed.primary));

    set_contents(*ed.path_edit, default);

    anchor := UI_Rect.{ ed.ui.size.x / 2 - 180, 36, 360, 0 };

    ed.path_popup = popup(ed.ui, anchor, ed, build_path_popup);
}

build_path_popup :: (ed: *Editor) {
    title := "Open scene";
    verb := "Open";

    if ed.path_action == .SAVE_SCENE {
        title = "Save scene as";
        verb = "Save";
    }

    if ed.path_action == .SAVE_PREFAB {
        title = "Save as prefab";
        verb = "Save";
    }

    for column(.{ gap = 8, padding = 12, width = 360 }) {
        for row(.{ gap = 6, align = .CENTER }) {
            icon(ifx ed.path_action == .SAVE_PREFAB then Icon.PREFAB else .SCENE, .{ size = theme().control_size, color = ifx ed.path_action == .SAVE_PREFAB then TINT_PREFAB else theme().accent });
            label(title);
        }

        field := text_field(*ed.path_edit, .{ font = .SANS, placeholder = "path/to/file", on_submit = handler(ed, path_confirmed) });

        focus_node(ed.ui, field);

        for row(.{ gap = 6 }) {
            spacer();
            button("Cancel", .{ variant = .SUBTLE, on_click = handler(ed, (ed: *Editor) {
                close_popup(ed.path_popup);
            }) });
            button(verb, .{ variant = .PRIMARY, on_click = handler(ed, path_confirmed) });
        }
    }
}

path_confirmed :: (ed: *Editor) {
    path := copy_string(contents(*ed.path_edit),, temp);

    close_popup(ed.path_popup);
    if !path.count return;

    if ed.path_action == {
        case .OPEN_SCENE; ask_open_scene(ed, path);
        case .SAVE_SCENE; editor_save_scene(ed, path);
        case .SAVE_PREFAB; save_selection_as_prefab(ed, path);
    }
}

// --- Creating ---

// What a create menu item makes: an entity kind or a particle effect, as a child or at the root.
Create_Item :: struct {
    ed: *Editor;
    kind: Create_Kind;
    particles: bool;
    preset: Particle_Preset;
    navigation: bool;
    nav: Nav_Create;
    parent: Entity;
}

// The items the create menus point at; they live as long as the editor.
Create_Items :: struct {
    kinds: [#run enum_highest_value(Create_Kind) + 1] Create_Item;
    effects: [#run enum_highest_value(Particle_Preset) + 1] Create_Item;
    navigation: [#run enum_highest_value(Nav_Create) + 1] Create_Item;
}

// The navigation things the create menu makes.
Nav_Create :: enum u8 {
    AGENT; // a capsule that walks the mesh
    OBSTACLE; // a box agents steer around and the mesh is cut by
    LINK; // an off-mesh link: a jump or a ladder between two points
    SURFACE; // a plane that is baked as walkable ground
}

nav_create_name :: (kind: Nav_Create) -> string {
    if kind == {
        case .AGENT; return "Nav Agent";
        case .OBSTACLE; return "Nav Obstacle";
        case .LINK; return "Off-Mesh Link";
        case .SURFACE; return "Walkable Surface";
    }

    return "";
}

// Creates a navigation entity: an entity of a base kind with a navigation component, as one undo step.
create_navigation :: (ed: *Editor, kind: Nav_Create, position := Vec3.{}, parent := NO_ENTITY) -> Entity {
    base := Create_Kind.EMPTY;
    if kind == .AGENT base = .CAPSULE;
    if kind == .OBSTACLE base = .BOX;
    if kind == .SURFACE base = .PLANE;

    begin_group(ed);
    e := create_entity(ed, base, position + ifx kind == .AGENT then Vec3.{ 0, 1, 0 } else .{}, parent);
    world := *ed.game.world;

    if kind == {
        case .AGENT; add_component_cmd(ed, e, component_info(Nav_Agent));
        case .OBSTACLE; add_component_cmd(ed, e, component_info(Nav_Obstacle));
        case .LINK; add_component_cmd(ed, e, component_info(Nav_Link));
        case .SURFACE; add_component_cmd(ed, e, component_info(Nav_Surface));
    }

    // The agent's origin is the capsule's centre, a metre over its feet; the link reaches 2 m along x.
    if kind == .AGENT {
        field := find_field(struct_fields(type_info(Nav_Agent),, temp), "base_offset");
        set_field_number(ed, component_target(e, component_id(Nav_Agent)), field.*, 1);
    }

    if kind == .LINK {
        field := find_field(struct_fields(type_info(Nav_Link),, temp), "end");
        set_field_vector(ed, component_target(e, component_id(Nav_Link)), field.*, .{ 2, 0, 0, 0 });
    }

    rename_entity(ed, e, unique_name(world, nav_create_name(kind)));
    end_group(ed);

    return e;
}

// Creates what the item names, under its parent, at the camera's pivot when it is a root.
create_item_picked :: (item: *Create_Item) {
    ed := item.ed;
    position := ifx is_valid(item.parent) then Vec3.{} else camera_pivot(ed.camera);

    if item.navigation {
        create_navigation(ed, item.nav, position, item.parent);
        return;
    }

    if !item.particles {
        create_entity(ed, item.kind, position, item.parent);
        return;
    }

    create_particles(ed, item.preset, position, item.parent);
}

// Creates a particle effect entity from a preset, as one undoable step, and selects it.
create_particles :: (ed: *Editor, preset: Particle_Preset, position := Vec3.{}, parent := NO_ENTITY) -> Entity {
    world := *ed.game.world;
    e := spawn_particles(ed.game, preset, position);

    name := tprint("%", preset);
    name = tprint("%1%2", slice(name, 0, 1), to_lower_copy(slice(name, 1, name.count - 1),, temp));
    add(world, e, Name.{ intern(unique_name(world, name)) });

    if is_valid(parent) set_parent(world, e, parent);

    update_world_matrices(world);
    record_created(ed, e, tprint("Create %", name));
    select_only(ed, e);
    after_scene_change(ed, false);

    return e;
}

effect_name :: (preset: Particle_Preset) -> string {
    if preset == {
        case .FIRE; return "Fire";
        case .SMOKE; return "Smoke";
        case .SPARKS; return "Sparks";
        case .FOUNTAIN; return "Fountain";
    }

    return "Effect";
}

create_icon :: (kind: Create_Kind) -> Icon {
    if kind == {
        case .EMPTY; return .EMPTY;
        case .BOX; return .CUBE;
        case .SPHERE; return .SPHERE;
        case .PLANE; return .PLANE;
        case .CAPSULE; return .CAPSULE;
        case .CYLINDER; return .CYLINDER;
        case .DIRECTIONAL_LIGHT; return .SUN;
        case .POINT_LIGHT; return .LIGHT;
        case .SPOT_LIGHT; return .SPOT_LIGHT;
        case .CAMERA; return .CAMERA;
    }

    return .NONE;
}

// The create entries, making children of `parent` (NO_ENTITY: roots). In temporary storage.
create_entries :: (ed: *Editor, parent: Entity) -> [] Menu_Entry {
    items := *ed.create_items;
    for *items.kinds {
        it.ed = ed;
        it.kind = cast(Create_Kind) it_index;
        it.parent = parent;
    }

    for *items.effects {
        it.ed = ed;
        it.particles = true;
        it.preset = cast(Particle_Preset) it_index;
        it.parent = parent;
    }

    for *items.navigation {
        it.ed = ed;
        it.navigation = true;
        it.nav = cast(Nav_Create) it_index;
        it.parent = parent;
    }

    entry :: (item: *Create_Item) -> Menu_Entry {
        return .{ label = create_kind_name(item.kind), icon = create_icon(item.kind), on_select = handler(item, create_item_picked) };
    }

    shapes: [..] Menu_Entry;
    shapes.allocator = temp;
    for kind: Create_Kind.[.BOX, .SPHERE, .PLANE, .CAPSULE, .CYLINDER] array_add(*shapes, entry(*items.kinds[kind]));

    lights: [..] Menu_Entry;
    lights.allocator = temp;
    for kind: Create_Kind.[.DIRECTIONAL_LIGHT, .POINT_LIGHT, .SPOT_LIGHT] array_add(*lights, entry(*items.kinds[kind]));

    effects: [..] Menu_Entry;
    effects.allocator = temp;
    for *items.effects array_add(*effects, Menu_Entry.{ label = effect_name(it.preset), icon = .PARTICLES, on_select = handler(it, create_item_picked) });

    nav_icons := Icon.[.NAV_AGENT, .NAV_OBSTACLE, .OFFMESH_LINK, .NAV_SURFACE];
    navigation: [..] Menu_Entry;
    navigation.allocator = temp;
    for *items.navigation array_add(*navigation, Menu_Entry.{ label = nav_create_name(it.nav), icon = nav_icons[it_index], on_select = handler(it, create_item_picked) });

    entries: [..] Menu_Entry;
    entries.allocator = temp;
    array_add(*entries, entry(*items.kinds[Create_Kind.EMPTY]));
    array_add(*entries, .{ label = "3D Object", icon = .CUBE, submenu = shapes });
    array_add(*entries, .{ label = "Light", icon = .LIGHT, submenu = lights });
    array_add(*entries, entry(*items.kinds[Create_Kind.CAMERA]));
    array_add(*entries, .{ label = "Effects", icon = .PARTICLES, submenu = effects });
    array_add(*entries, .{ label = "Navigation", icon = .NAV, submenu = navigation });

    return entries;
}

// Opens the create menu at `anchor`; new entities become children of `parent`.
open_create_menu :: (ed: *Editor, parent: Entity, anchor: UI_Rect, at_pointer: bool) {
    if !ed.ui return;

    entries := create_entries(ed, parent);
    if at_pointer context_menu(ed.ui, entries, .{ min_width = 180 });
    else open_menu(ed.ui, entries, anchor, .{ min_width = 180 });
}

// --- The entity menu ---

// Opens the menu for the selection (right click on a row or in the viewport).
open_entity_menu :: (ed: *Editor, e: Entity) {
    if !ed.ui return;

    entries: [..] Menu_Entry;
    entries.allocator = temp;

    array_add(*entries, .{ label = "Create Child", icon = .PLUS, submenu = create_entries(ed, e) });
    array_add(*entries, menu_separator());
    array_add(*entries, .{ label = "Rename", shortcut = "F2", on_select = handler(ed, (ed: *Editor) {
        begin_rename(ed, ed.primary);
    }) });
    array_add(*entries, .{ label = "Duplicate", icon = .COPY, shortcut = "Ctrl+D", on_select = handler(ed, (ed: *Editor) {
        duplicate_selection(ed);
    }) });
    array_add(*entries, .{ label = "Delete", icon = .TRASH, shortcut = "Del", on_select = handler(ed, (ed: *Editor) {
        delete_selection(ed);
    }) });
    array_add(*entries, menu_separator());
    array_add(*entries, .{ label = "Frame Selected", icon = .SEARCH, shortcut = "F", on_select = handler(ed, (ed: *Editor) {
        frame_selection(ed);
    }) });
    array_add(*entries, .{ label = "Unparent", enabled = is_valid(parent_of(*ed.game.world, e)), on_select = handler(ed, (ed: *Editor) {
        hierarchy_drop(ed, NO_ENTITY);
    }) });
    array_add(*entries, menu_separator());
    add_prefab_entries(ed, e, *entries);

    context_menu(ed.ui, entries, .{ min_width = 200 });
}

add_prefab_entries :: (ed: *Editor, e: Entity, entries: *[..] Menu_Entry) {
    root := prefab_root(*ed.game.world, e);
    instance := is_valid(root);

    array_add(entries, .{ label = "Save as Prefab…", icon = .PREFAB, enabled = is_valid(e), on_select = handler(ed, (ed: *Editor) {
        ask_path(ed, .SAVE_PREFAB);
    }) });
    array_add(entries, .{ label = "Apply to Prefab", enabled = instance, on_select = handler(ed, (ed: *Editor) {
        prefab_action(ed, true);
    }) });
    array_add(entries, .{ label = "Revert to Prefab", icon = .UNDO, enabled = instance, on_select = handler(ed, (ed: *Editor) {
        prefab_action(ed, false);
    }) });
}

// Saves the primary selection's subtree as a prefab file, which the selection then becomes an
// instance of.
save_selection_as_prefab :: (ed: *Editor, path: string) -> bool {
    e := ed.primary;
    if !is_valid(e) || !alive(*ed.game.world, e) return false;

    preview := timeline_suspend_preview(ed);
    prefab := save_prefab(ed.game, e, path);
    timeline_resume_preview(ed, preview);

    if !is_valid(prefab) {
        log("Cannot save the prefab %", path, level = .ERROR);
        return false;
    }

    log("Saved the prefab %", path);
    bump_structure(ed);

    return true;
}

// Applies the primary selection's instance to its prefab, or reverts it.
prefab_action :: (ed: *Editor, apply: bool) {
    root := prefab_root(*ed.game.world, ed.primary);
    if !is_valid(root) return;

    if apply {
        preview := timeline_suspend_preview(ed);
        defer timeline_resume_preview(ed, preview);

        record_overrides(ed.game, root);
        if apply_to_prefab(ed.game, root) log("Applied % to its prefab", display_name(*ed.game.world, root));
    } else {
        if revert_instance(ed.game, root) log("Reverted %", display_name(*ed.game.world, root));
    }

    // The prefab system rewrote entities behind the history's back.
    clear_undo(ed);
    after_scene_change(ed, true);
}

// --- The menu bar ---

fill_file_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;

    array_add(items, .{ label = "New Scene", icon = .FILE_BLANK, shortcut = "Ctrl+N", on_select = handler(ed, ask_new_scene) });
    array_add(items, .{ label = "Open Scene…", icon = .FOLDER_OPEN, shortcut = "Ctrl+O", on_select = handler(ed, (ed: *Editor) {
        ask_path(ed, .OPEN_SCENE);
    }) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Save Scene", icon = .SAVE, shortcut = "Ctrl+S", on_select = handler(ed, save_scene_clicked) });
    array_add(items, .{ label = "Save Scene As…", shortcut = "Ctrl+Shift+S", on_select = handler(ed, (ed: *Editor) {
        ask_path(ed, .SAVE_SCENE);
    }) });
}

fill_edit_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;
    has_selection := ed.selection.count > 0;

    undo_text := ifx can_undo(ed) then tprint("Undo %", undo_label(ed)) else "Undo";

    redo_label := "Redo";
    if ed.undo.undone.count redo_label = tprint("Redo %", ed.undo.undone[ed.undo.undone.count - 1].label);

    array_add(items, .{ label = undo_text, icon = .UNDO, shortcut = "Ctrl+Z", enabled = can_undo(ed), on_select = handler(ed, (ed: *Editor) {
        undo(ed);
    }) });
    array_add(items, .{ label = redo_label, icon = .REDO, shortcut = "Ctrl+Y", enabled = ed.undo.undone.count > 0, on_select = handler(ed, (ed: *Editor) {
        redo(ed);
    }) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Duplicate", icon = .COPY, shortcut = "Ctrl+D", enabled = has_selection, on_select = handler(ed, (ed: *Editor) {
        duplicate_selection(ed);
    }) });
    array_add(items, .{ label = "Delete", icon = .TRASH, shortcut = "Del", enabled = has_selection, on_select = handler(ed, (ed: *Editor) {
        delete_selection(ed);
    }) });
    array_add(items, .{ label = "Rename", shortcut = "F2", enabled = has_selection, on_select = handler(ed, (ed: *Editor) {
        begin_rename(ed, ed.primary);
    }) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Select All", shortcut = "Ctrl+A", on_select = handler(ed, (ed: *Editor) {
        select_all(ed);
    }) });
    array_add(items, .{ label = "Deselect", shortcut = "Esc", enabled = has_selection, on_select = handler(ed, (ed: *Editor) {
        clear_selection(ed);
    }) });
    array_add(items, .{ label = "Frame Selected", shortcut = "F", enabled = has_selection, on_select = handler(ed, (ed: *Editor) {
        frame_selection(ed);
    }) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Play", icon = .PLAY, shortcut = "Ctrl+P", on_select = handler(ed, toggle_play) });
    array_add(items, .{ label = "Pause", icon = .PAUSE, shortcut = "Ctrl+Shift+P", enabled = is_playing(ed), on_select = handler(ed, (ed: *Editor) {
        editor_pause(ed);
    }) });
    array_add(items, .{ label = "Step", icon = .STEP, enabled = true, on_select = handler(ed, (ed: *Editor) {
        editor_step(ed);
    }) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Preferences", icon = .GEAR, on_select = handler(ed, (ed: *Editor) {
        dock_select(ed.dock, "preferences");
    }) });
}

fill_entity_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;
    for create_entries(ed, NO_ENTITY) array_add(items, it);

    array_add(items, menu_separator());
    array_add(items, .{ label = "Add Script…", icon = .SCRIPT, on_select = handler(ed, ask_script_name) });
    array_add(items, menu_separator());
    add_prefab_entries(ed, ed.primary, items);
}

// The component types the Component menu offers: saved, shown, and not the ones every entity has.
Component_Pick :: struct {
    ed: *Editor;
    info: *Component_Info;
}

addable_component :: (info: *Component_Info) -> bool {
    if info.flags & (.TRANSIENT | .HIDDEN) return false;
    if info.type == Name || info.type == Parent || info.type == Transform return false;
    return true;
}

fill_component_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;
    e := ed.primary;
    has_entity := is_valid(e) && alive(*ed.game.world, e);

    if ed.component_picks.count != component_registry.count {
        array_resize(*ed.component_picks, component_registry.count);
    }

    // One submenu per category, in this order; a category with no addable component is left out.
    CATEGORIES :: string.["Rendering", "Effects", "Physics", "Audio", "Animation", "Navigation", "Scripts", "Prefabs", "Other"];
    CATEGORY_ICONS :: Icon.[.MESH, .PARTICLES, .RIGID_BODY, .AUDIO, .ANIMATOR, .NAV, .SCRIPT, .PREFAB, .GEAR];

    for category, category_index: CATEGORIES {
        entries: [..] Menu_Entry;
        entries.allocator = temp;

        for *info: component_registry {
            if !addable_component(info) continue;

            icon_kind, _, group := component_look(info.name);
            if is_script(ed.game, info) group = "Scripts";
            if group != category continue;

            pick := *ed.component_picks[it_index];
            pick.ed = ed;
            pick.info = info;

            present := has_entity && has_raw(*ed.game.world, e, info.id);

            array_add(*entries, .{ label = pretty_name(info.name), icon = icon_kind, checked = present, enabled = has_entity, on_select = handler(pick, (pick: *Component_Pick) {
                ed := pick.ed;
                if has_raw(*ed.game.world, ed.primary, pick.info.id) remove_component_cmd(ed, ed.primary, pick.info);
                else add_component_cmd(ed, ed.primary, pick.info);
            }) });
        }

        if entries.count array_add(items, .{ label = category, icon = CATEGORY_ICONS[category_index], enabled = has_entity, submenu = entries });
    }
}

// The View menu: the interface's size.
fill_view_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;

    array_add(items, .{ label = "Zoom In", icon = .PLUS, shortcut = ZOOM_IN_TEXT, on_select = handler(ed, editor_zoom_in) });
    array_add(items, .{ label = "Zoom Out", icon = .MINUS, shortcut = ZOOM_OUT_TEXT, on_select = handler(ed, editor_zoom_out) });
    array_add(items, .{ label = "Actual Size", shortcut = ZOOM_RESET_TEXT, on_select = handler(ed, editor_zoom_reset) });
}

fill_window_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;

    for *ed.pane_picks {
        it.ed = ed;
        it.index = it_index;
        pane := EDITOR_PANES[it_index];

        array_add(items, .{ label = pane.title, icon = pane_icon(pane.id), on_select = handler(it, (pick: *Pane_Pick) {
            dock_select(pick.ed.dock, EDITOR_PANES[pick.index].id);
        }) });
    }

    for ed.plugins.panes {
        array_add(items, .{ label = it.title, icon = .GEAR, on_select = handler(it, (pane: *Plugin_Pane) {
            dock_select(pane.ed.dock, pane.id);
        }) });
    }

    array_add(items, menu_separator());
    array_add(items, .{ label = "Save Layout", icon = .SAVE, on_select = handler(ed, (ed: *Editor) {
        editor_save_layout(ed);
    }) });
    array_add(items, .{ label = "Load Layout", on_select = handler(ed, (ed: *Editor) {
        editor_load_layout(ed);
    }) });
    array_add(items, .{ label = "Reset Layout", icon = .REFRESH, on_select = handler(ed, (ed: *Editor) {
        editor_reset_layout(ed);
    }) });
    array_add(items, menu_separator());
    array_add(items, .{ label = "Grid", checked = ed.show_grid, on_select = handler(ed, (ed: *Editor) {
        ed.show_grid = !ed.show_grid;
    }) });
    array_add(items, .{ label = "Scene Gizmos", checked = ed.show_scene_gizmos, on_select = handler(ed, (ed: *Editor) {
        ed.show_scene_gizmos = !ed.show_scene_gizmos;
    }) });
}

// The Tools menu: the plugins' viewport tools, their commands and the command palette.
fill_tools_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;

    for ed.plugins.tools {
        array_add(items, .{ label = it.label, icon = .RECT_TOOL, checked = ed.plugins.active_tool == it, on_select = handler(it, (tool: *Plugin_Tool) {
            toggle_tool(tool);
        }) });
    }

    if ed.plugins.tools.count array_add(items, menu_separator());

    for ed.plugins.commands {
        array_add(items, .{ label = it.label, shortcut = it.shortcut_text, on_select = handler(it, (command: *Plugin_Command) {
            run_plugin_command(command.ed, command);
        }) });
    }

    if !ed.plugins.commands.count && !ed.plugins.tools.count {
        array_add(items, .{ label = "No plugins: add .jai files to the project's editor folder", enabled = false });
    }

    array_add(items, menu_separator());
    array_add(items, .{ label = "Command Palette…", icon = .SEARCH, shortcut = "Ctrl+Shift+K", on_select = handler(ed, (ed: *Editor) {
        open_palette(ed);
    }) });
}

// The icon a pane shows in the Window menu.
pane_icon :: (id: string) -> Icon {
    if id == {
        case "viewport"; return .CAMERA;
        case "hierarchy"; return .EXPAND_ALL;
        case "inspector"; return .SEARCH;
        case "assets"; return .FOLDER;
        case "console"; return .INFO;
        case "profiler"; return .WAVEFORM;
        case "render"; return .IMAGE;
        case "physics"; return .RIGID_BODY;
        case "navigation"; return .NAV;
        case "timeline"; return .KEYFRAME;
        case "theme"; return .MATERIAL;
        case "preferences"; return .GEAR;
    }

    return .NONE;
}

Pane_Pick :: struct {
    ed: *Editor;
    index: int;
}

fill_help_menu :: (data: *void, items: *[..] Menu_Entry) {
    ed := cast(*Editor) data;
    array_add(items, .{ label = "Keyboard Shortcuts", icon = .KEYBOARD, shortcut = "F1", on_select = handler(ed, show_shortcuts) });
}

// The shortcut sheet: a section title starts with "#"; otherwise the action, then its keys. Keys
// are separated by spaces and drawn as keycaps; "/" between them means either.
SHORTCUTS :: [2] string.[
    .["#Tools", ""],
    .["Select", "Q"],
    .["Move", "W"],
    .["Rotate", "E"],
    .["Scale", "R"],
    .["World or local space", "X"],
    .["Toggle snapping while dragging", "Ctrl"],
    .["#Camera", ""],
    .["Frame the selection", "F"],
    .["Fly", "Right-drag W A S D"],
    .["Orbit", "Alt Left-drag"],
    .["Pan", "Middle-drag"],
    .["Zoom", "Wheel"],
    .["Send agents to a point", "Shift Right-click"],
    .["#Editing", ""],
    .["Rename", "F2"],
    .["Duplicate", "Ctrl D"],
    .["Delete", "Del"],
    .["Undo", "Ctrl Z"],
    .["Redo", "Ctrl Y"],
    .["#Scene", ""],
    .["New scene", "Ctrl N"],
    .["Open scene", "Ctrl O"],
    .["Save scene", "Ctrl S"],
    .["Play or stop", "Ctrl P"],
    .["Build scripts", "Ctrl R"],
    .["Pause", "Ctrl Shift P"],
    .["#View", ""],
    .["Zoom in", "Ctrl ="],
    .["Zoom out", "Ctrl -"],
    .["Actual size", "Ctrl 0"],
    .["This sheet", "F1"],
];

// A key drawn as a small keycap.
keycap :: (text: string) {
    t := theme();
    for row(.{ padding_x = 6, min_height = 20, min_width = 20, align = .CENTER, radius = 4,
               background = with_alpha(t.text, 0.08), shadow = .{ color = with_alpha(t.shadow, 0.5), offset_y = 1 } }) {
        label(text, .{ size = caption_size(), no_elide = true });
    }
}

show_shortcuts :: (ed: *Editor) {
    if !ed.ui return;

    anchor := UI_Rect.{ ed.ui.size.x / 2 - 210, 60, 420, 0 };

    ed.path_popup = popup(ed.ui, anchor, ed, (ed: *Editor) {
        for column(.{ gap = 2, padding = 14, width = 420 }) {
            for row(.{ gap = 8, align = .CENTER, padding_y = 2 }) {
                icon(.KEYBOARD, .{ size = theme().control_size, muted = true });
                label("Keyboard Shortcuts", .{ grow = 1 });
            }

            for SHORTCUTS {
                if begins_with(it[0], "#") {
                    for row(.{ padding_y = 4 }) {} // a gap before the section
                    label(slice(it[0], 1, it[0].count - 1), .{ size = caption_size(), muted = true });
                    continue;
                }

                for row(.{ gap = 4, align = .CENTER, min_height = 24 }) {
                    label(it[0], .{ grow = 1 });
                    for key: split(it[1], " ",, temp) keycap(key);
                }
            }
        }
    });
}

// Plays from the edit view, or stops a running game.
toggle_play :: (ed: *Editor) {
    if is_playing(ed) editor_stop(ed);
    else editor_play(ed);
}

// Builds the menu bar.
build_menu_bar :: (ed: *Editor) {
    menus := Menu_Bar_Menu.[
        .{ label = "File", fill = fill_file_menu, data = ed },
        .{ label = "Edit", fill = fill_edit_menu, data = ed },
        .{ label = "Entity", fill = fill_entity_menu, data = ed },
        .{ label = "Component", fill = fill_component_menu, data = ed },
        .{ label = "Tools", fill = fill_tools_menu, data = ed },
        .{ label = "View", fill = fill_view_menu, data = ed },
        .{ label = "Window", fill = fill_window_menu, data = ed },
        .{ label = "Help", fill = fill_help_menu, data = ed },
    ];

    // The menu bar is the window's title bar when the window draws its own: it clears the system's
    // buttons, and the empty space drags the window.
    bar := row(.{ align = .CENTER, background = theme().surface });

    mark_window_drag(bar.node);

    for bar {
        title_leading_inset();
        menu_bar(menus);
        title_drag_area();
        window_controls();
    }
}
