// Every edit the panes make to the scene goes through here, so every edit is undoable: field
// writes (the reflection path), creating, deleting, duplicating, reparenting and renaming
// entities, adding and removing components, and the selection all of it works on.

// --- Change counters ---

// The hierarchy, the selection, the set of components or the play state changed: panes that list
// them rebuild.
bump_structure :: (ed: *Editor) {
    ed.structure_rev += 1;
}

// A value inside a component changed: widgets that show values repaint.
bump_values :: (ed: *Editor) {
    ed.values_rev += 1;
}

// --- Selection ---

// The selection is another set of entities now: the panes update and the plugins hear of it.
selection_changed :: (ed: *Editor) {
    ed.selection_rev += 1;
    bump_structure(ed);
    fire_hook(ed, .SELECTION_CHANGED);
}

// Whether the entity is selected.
is_selected :: (ed: *Editor, e: Entity) -> bool {
    for ed.selection if it == e return true;
    return false;
}

// Selects only `e` (or clears the selection for NO_ENTITY). The selection is shared by every pane.
select_only :: (ed: *Editor, e: Entity) {
    if ed.selection.count == 1 && ed.selection[0] == e && ed.primary == e return;
    if ed.selection.count == 0 && !is_valid(e) return;

    ed.selection.count = 0;

    if is_valid(e) && alive(*ed.game.world, e) {
        array_add(*ed.selection, e);
        ed.primary = e;
    } else {
        ed.primary = NO_ENTITY;
    }

    selection_changed(ed);
}

// Adds `e` to the selection, or takes it out when it is already in (ctrl-click).
toggle_select :: (ed: *Editor, e: Entity) {
    if !alive(*ed.game.world, e) return;

    for ed.selection {
        if it == e {
            array_ordered_remove_by_index(*ed.selection, it_index);
            if ed.primary == e ed.primary = ifx ed.selection.count then ed.selection[ed.selection.count - 1] else NO_ENTITY;

            selection_changed(ed);

            return;
        }
    }

    array_add(*ed.selection, e);
    ed.primary = e;
    selection_changed(ed);
}

// Adds `e` to the selection and makes it the primary one (shift-click).
select_add :: (ed: *Editor, e: Entity) {
    if !alive(*ed.game.world, e) return;

    if !is_selected(ed, e) array_add(*ed.selection, e);

    ed.primary = e;
    selection_changed(ed);
}

// Empties the selection.
clear_selection :: (ed: *Editor) {
    select_only(ed, NO_ENTITY);
}

// The entity the inspector shows, or NO_ENTITY.
selected_entity :: (ed: *Editor) -> Entity {
    if is_valid(ed.primary) && alive(*ed.game.world, ed.primary) return ed.primary;
    return NO_ENTITY;
}

// Drops dead entities from the selection.
prune_selection :: (ed: *Editor) {
    world := *ed.game.world;
    changed := false;

    i := 0;

    while i < ed.selection.count {
        if alive(world, ed.selection[i]) {
            i += 1;
        } else {
            array_ordered_remove_by_index(*ed.selection, i);
            changed = true;
        }
    }

    if !alive(world, ed.primary) {
        ed.primary = ifx ed.selection.count then ed.selection[ed.selection.count - 1] else NO_ENTITY;
        changed = true;
    }

    if changed selection_changed(ed);
}

// The selected entities that are not below another selected entity: what delete and duplicate act on.
selection_roots :: (ed: *Editor) -> [..] Entity {
    roots: [..] Entity;
    roots.allocator = temp;
    world := *ed.game.world;

    for ed.selection {
        below := false;
        at := parent_of(world, it);

        while is_valid(at) {
            if is_selected(ed, at) {
                below = true;
                break;
            }

            at = parent_of(world, at);
        }

        if !below array_add(*roots, it);
    }

    return roots;
}

// --- Field edits (the reflection path) ---

// Writes `bytes` at `field.offset` of the target, as one undoable edit. Returns false when the
// target is gone or the value is the same already. During a drag (`begin_drag`) repeated edits of
// one field are one history entry.
set_field_bytes :: (ed: *Editor, target: Edit_Target, field: Field, bytes: [] u8) -> bool {
    base := target_base(ed.game, target);
    if !base || bytes.count != field.size return false;

    destination := base + field.offset;
    if memcmp(destination, bytes.data, bytes.count) == 0 return false;

    command: Command;
    command.kind = .FIELD;
    command.entity = target.entity;
    command.component = target.component;
    command.raw = target.raw;
    command.offset = field.offset;
    command.merge_token = ed.undo.drag_token;

    label := target.label;

    if !target.raw {
        info := component_registry[target.component];
        label = ifx field.name.count then tprint("%.%", info.name, field.name) else info.name; // no name: the whole component
    }

    command.label = label_copy(label);
    array_resize(*command.before, bytes.count);
    array_resize(*command.after, bytes.count);
    memcpy(command.before.data, destination, bytes.count);
    memcpy(command.after.data, bytes.data, bytes.count);

    memcpy(destination, bytes.data, bytes.count);
    push_command(ed, command);

    bump_values(ed);
    if !target.raw && component_registry[target.component].type == Transform update_world_matrices(*ed.game.world);
    if !target.raw && component_registry[target.component].type == Name bump_structure(ed);
    if target.raw && ed.on_raw_change.proc ed.on_raw_change.proc(ed.on_raw_change.data, target.raw);

    return true;
}

// Sets an INT or FLOAT field from a number. Returns false for a field that is not one (a vector is
// `set_field_vector`'s).
set_field_number :: (ed: *Editor, target: Edit_Target, field: Field, value: float64) -> bool {
    base := target_base(ed.game, target);
    if !base return false;

    scratch: [8] u8;
    if field.size > scratch.count return false;

    scratch_field := field;
    scratch_field.offset = 0;
    write_number(scratch_field, scratch.data, value);

    return set_field_bytes(ed, target, field, .{ field.size, scratch.data });
}

// Sets a BOOL field.
set_field_bool :: (ed: *Editor, target: Edit_Target, field: Field, value: bool) -> bool {
    v := value;
    return set_field_bytes(ed, target, field, bytes_of(*v));
}

// Sets an ENUM or FLAGS field from its integer value.
set_field_enum :: (ed: *Editor, target: Edit_Target, field: Field, value: s64) -> bool {
    scratch: [8] u8;
    scratch_field := field;
    scratch_field.offset = 0;
    write_enum_value(scratch_field, scratch.data, value);

    return set_field_bytes(ed, target, field, .{ field.size, scratch.data });
}

// Sets a VECTOR2, VECTOR3 or VECTOR4 field from up to four components. A
// QUATERNION field takes Euler degrees in x, y, z.
set_field_vector :: (ed: *Editor, target: Edit_Target, field: Field, value: Vec4) -> bool {
    if field.kind == {
        case .VECTOR2;
            v := Vec2.{ value.x, value.y };

            return set_field_bytes(ed, target, field, bytes_of(*v));
        case .VECTOR3;
            v := Vec3.{ value.x, value.y, value.z };

            return set_field_bytes(ed, target, field, bytes_of(*v));
        case .VECTOR4;
            v := value;

            return set_field_bytes(ed, target, field, bytes_of(*v));
        case .QUATERNION;
            q := quat_from_degrees(.{ value.x, value.y, value.z });

            return set_field_bytes(ed, target, field, bytes_of(*q));
        case; return false; // not a vector field
    }
}

// Sets a STRING field (the text is interned, as components expect).
set_field_string :: (ed: *Editor, target: Edit_Target, field: Field, text: string) -> bool {
    s := intern(text);
    return set_field_bytes(ed, target, field, bytes_of(*s));
}

// Sets an ENTITY field.
set_field_entity :: (ed: *Editor, target: Edit_Target, field: Field, value: Entity) -> bool {
    v := value;
    return set_field_bytes(ed, target, field, bytes_of(*v));
}

// --- Components ---

// Adds a component with its default value, undoably. Returns false if the entity already has it.
add_component_cmd :: (ed: *Editor, e: Entity, info: *Component_Info) -> bool {
    world := *ed.game.world;
    if !alive(world, e) || has_raw(world, e, info.id) return false;

    command: Command;
    command.kind = .ADD_COMPONENT;
    command.entity = e;
    command.component = info.id;
    command.label = label_copy(tprint("Add %", info.name));

    // A null source makes the component's default value; keep a copy of it for redo.
    add_raw(world, e, info.id, null);
    array_resize(*command.after, max(info.size, 1));
    if info.size memcpy(command.after.data, component_pointer(world, e, info.id), info.size);

    push_command(ed, command);

    after_scene_change(ed, false);

    return true;
}

// Removes a component, undoably. Returns false if the entity does not have it.
remove_component_cmd :: (ed: *Editor, e: Entity, info: *Component_Info) -> bool {
    world := *ed.game.world;
    if !alive(world, e) || !has_raw(world, e, info.id) return false;

    command: Command;
    command.kind = .REMOVE_COMPONENT;
    command.entity = e;
    command.component = info.id;
    command.label = label_copy(tprint("Remove %", info.name));

    array_resize(*command.before, max(info.size, 1));
    pointer := component_pointer(world, e, info.id);
    if info.size memcpy(command.before.data, pointer, info.size);

    if info.holds_arrays {
        own_arrays(info.info, command.before.data, world.allocator);
        command.layout = component_layout(info);
    }

    remove_raw(world, e, info.id);
    push_command(ed, command);

    after_scene_change(ed, false);

    return true;
}

// --- Entities ---

// What the "create" menu can make.
Create_Kind :: enum u8 {
    EMPTY;
    BOX;
    SPHERE;
    PLANE;
    CAPSULE;
    CYLINDER;
    DIRECTIONAL_LIGHT;
    POINT_LIGHT;
    SPOT_LIGHT;
    CAMERA;
}

// A readable name for a kind, also the new entity's name.
create_kind_name :: (kind: Create_Kind) -> string {
    if kind == {
        case .EMPTY; return "Empty";
        case .BOX; return "Box";
        case .SPHERE; return "Sphere";
        case .PLANE; return "Plane";
        case .CAPSULE; return "Capsule";
        case .CYLINDER; return "Cylinder";
        case .DIRECTIONAL_LIGHT; return "Directional Light";
        case .POINT_LIGHT; return "Point Light";
        case .SPOT_LIGHT; return "Spot Light";
        case .CAMERA; return "Camera";
    }

    return "Entity";
}

// A mesh asset of a primitive, made on first use and found by name afterwards.
primitive_mesh :: (game: *Game, kind: Create_Kind) -> Mesh_Handle {
    name := create_kind_name(kind);
    existing := find(*game.assets.meshes, name);

    if is_valid(existing) return existing;

    mesh: Mesh;

    if kind == {
        case .BOX; mesh = make_box();
        case .SPHERE; mesh = make_sphere(0.5, 24, 12);
        case .PLANE; mesh = make_plane(10);
        case .CAPSULE; mesh = make_capsule();
        case .CYLINDER; mesh = make_cylinder();
        case; return .{};
    }

    return add_mesh(*game.assets, mesh, name);
}

// The material new primitives get, made on first use.
default_material :: (game: *Game) -> Material_Handle {
    existing := find(*game.assets.materials, "Default");
    if is_valid(existing) return existing;

    return add_material(*game.assets, .{}, "Default");
}

// A name not used by another entity: "Box", then "Box (1)", "Box (2)"...
unique_name :: (world: *World, base: string) -> string {
    if !is_valid(find_entity(world, base)) return base;

    n := 1;

    while true {
        candidate := tprint("% (%)", base, n);
        if !is_valid(find_entity(world, candidate)) return candidate;
        n += 1;
    }

    return base;
}

// Records that `e` and everything under it now exist, so undo deletes them and redo brings them back.
record_created :: (ed: *Editor, e: Entity, label: string) {
    command: Command;
    command.kind = .SUBTREE;
    command.entity = e;
    command.exists_after = true;
    command.parent = parent_of(*ed.game.world, e);
    command.label = label_copy(label);

    list := subtree_in_scene_order(*ed.game.world, e);
    for list array_add(*command.list, it);

    push_command(ed, command);
    fire_entity_hook(ed, .ENTITY_CREATED, e);
}

// Makes a new entity of a kind at `position`, under `parent` (NO_ENTITY: at the top), selects it.
// One undo step.
create_entity :: (ed: *Editor, kind: Create_Kind, position := Vec3.{}, parent := NO_ENTITY) -> Entity {
    game := ed.game;
    world := *game.world;

    // What a plugin's hook does when it hears of the new entity is part of the same step.
    begin_group(ed);
    defer end_group(ed);

    e := spawn(world);

    add(world, e, Name.{ intern(unique_name(world, create_kind_name(kind))) });
    add(world, e, Transform.{ position = position });

    if kind == {
        case .BOX; #through;
        case .SPHERE; #through;
        case .PLANE; #through;
        case .CAPSULE; #through;
        case .CYLINDER;
            add(world, e, Mesh_Renderer.{ mesh = primitive_mesh(game, kind), material = default_material(game) });
        case .DIRECTIONAL_LIGHT;
            add(world, e, Light.{ kind = .DIRECTIONAL });
            add(world, e, Transform.{ position = position, rotation = quat_look(normalize(Vec3.{ -0.4, -1, -0.3 })) });
        case .POINT_LIGHT;
            add(world, e, Light.{ kind = .POINT });
        case .SPOT_LIGHT;
            add(world, e, Light.{ kind = .SPOT });
        case .CAMERA;
            add(world, e, Camera.{});
        case .EMPTY; // a name and a transform only
    }

    if is_valid(parent) set_parent(world, e, parent);

    update_world_matrices(world);
    record_created(ed, e, tprint("Create %", create_kind_name(kind)));
    select_only(ed, e);
    after_scene_change(ed, false);

    return e;
}

// Deletes the selected entities (and what is under them). One undo step.
delete_selection :: (ed: *Editor) -> int {
    roots := selection_roots(ed);
    deleted := 0;

    begin_group(ed);

    for roots {
        if delete_entity(ed, it) deleted += 1;
    }

    end_group(ed);

    return deleted;
}

// Deletes an entity and what is under it, undoably.
delete_entity :: (ed: *Editor, e: Entity) -> bool {
    world := *ed.game.world;
    if !alive(world, e) return false;

    command: Command;
    command.kind = .SUBTREE;
    command.entity = e;
    command.exists_after = false;
    command.parent = parent_of(world, e);
    command.label = label_copy(tprint("Delete %", name_of(world, e)));

    begin_group(ed);
    defer end_group(ed);

    fire_entity_hook(ed, .ENTITY_DESTROYED, e); // still alive: it goes right after

    // The command owns the entity's text and handle list from now on: run it forwards.
    set_subtree_present(ed, *command, false);
    push_command(ed, command);

    after_scene_change(ed, true);

    return true;
}

// Duplicates the selected entities (each with its descendants) and selects the copies. One undo step.
duplicate_selection :: (ed: *Editor) -> int {
    roots := selection_roots(ed);
    copies: [..] Entity;
    copies.allocator = temp;

    begin_group(ed);

    for roots {
        copy := duplicate_entity(ed, it);
        if is_valid(copy) array_add(*copies, copy);
    }

    end_group(ed);

    if copies.count {
        select_only(ed, copies[0]);
        for index: 1..copies.count - 1 select_add(ed, copies[index]);
    }

    return copies.count;
}

// Duplicates an entity and everything under it; the copy's name gets a numeric suffix. Returns the copy.
duplicate_entity :: (ed: *Editor, e: Entity) -> Entity {
    world := *ed.game.world;
    preview := timeline_suspend_preview(ed);
    copy := copy_entity(world, e);

    timeline_resume_preview(ed, preview);

    if !is_valid(copy) return NO_ENTITY;

    begin_group(ed);
    defer end_group(ed);

    name := get(world, copy, Name);
    if name name.text = intern(unique_name(world, name.text));

    update_world_matrices(world);
    record_created(ed, copy, tprint("Duplicate %", name_of(world, e)));
    after_scene_change(ed, false);

    return copy;
}

// Makes `child` a child of `parent` (NO_ENTITY: a root). With `keep_world` the child stays where it
// is in the world. Refuses cycles. One undo step.
reparent :: (ed: *Editor, child: Entity, parent: Entity, keep_world := true) -> bool {
    world := *ed.game.world;
    if !alive(world, child) || (is_valid(parent) && !alive(world, parent)) return false;
    if parent_of(world, child) == parent return false;

    update_world_matrices(world);
    transform := get(world, child, Transform);
    world_before := world_transform(world, child);

    command: Command;
    command.kind = .REPARENT;
    command.entity = child;
    command.parent = parent_of(world, child);
    command.parent_after = parent;
    command.label = label_copy(tprint("Reparent %", name_of(world, child)));

    if transform {
        command.has_transform = true;
        command.local_before = transform.*;
    }

    if !set_parent(world, child, parent) {
        free_command(*command);
        return false;
    }

    // Adding or removing the Parent component moved the entity's storage: look the transform up again.
    transform = get(world, child, Transform);

    if transform {
        if keep_world {
            parent_world := ifx is_valid(parent) then world_transform(world, parent) else Transform.{};
            transform.* = local_from_world(parent_world, world_before);
        }

        command.local_after = transform.*;
    }

    push_command(ed, command);
    after_scene_change(ed, false);

    return true;
}

// The transform a child needs under `parent_world` to sit where `world` is.
local_from_world :: (parent_world: Transform, world: Transform) -> Transform {
    result: Transform;
    inverse_rotation := conjugate(parent_world.rotation);

    result.rotation = normalize_or(inverse_rotation * world.rotation, Quat.IDENTITY);
    result.scale = .{ world.scale.x / parent_world.scale.x, world.scale.y / parent_world.scale.y, world.scale.z / parent_world.scale.z };

    offset := inverse_rotation * (world.position - parent_world.position);

    result.position = .{ offset.x / parent_world.scale.x, offset.y / parent_world.scale.y, offset.z / parent_world.scale.z };

    return result;
}

// Renames an entity (adding a Name if it has none). One undo step.
rename_entity :: (ed: *Editor, e: Entity, text: string) -> bool {
    world := *ed.game.world;
    if !alive(world, e) return false;

    begin_group(ed);
    defer end_group(ed);

    if !has(world, e, Name) add_component_cmd(ed, e, component_info(Name));

    fields := struct_fields(type_info(Name),, temp);
    field := find_field(fields, "text");
    target := component_target(e, component_id(Name));

    return set_field_string(ed, target, field.*, text);
}
