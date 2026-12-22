// What the inspector edits and how, without any widgets: edits that reach every selected entity as
// one undo step, component actions (reset, copy, paste, remove), the fold state of component cards,
// and the icon, tint and category a component type gets. Widgets and tests call these.

// --- Several entities at once ---

// The targets an edit of `target` reaches: the same component of every selected entity that has
// it when `target` belongs to the selection and more than one entity is selected, else `target`.
// In temporary storage.
edit_targets :: (ed: *Editor, target: Edit_Target) -> [..] Edit_Target {
    list: [..] Edit_Target;
    list.allocator = temp;

    if target.raw || ed.selection.count < 2 || !is_selected(ed, target.entity) {
        array_add(*list, target);
        return list;
    }

    for ed.selection {
        if has_raw(*ed.game.world, it, target.component) array_add(*list, component_target(it, target.component));
    }

    if !list.count array_add(*list, target);

    return list;
}

// Whether the selection disagrees about a field's value (the bytes differ between entities).
field_is_mixed :: (ed: *Editor, target: Edit_Target, field: Field) -> bool {
    targets := edit_targets(ed, target);
    if targets.count < 2 return false;

    first := target_base(ed.game, targets[0]);
    if !first return false;

    for i: 1..targets.count - 1 {
        base := target_base(ed.game, targets[i]);
        if base && memcmp(base + field.offset, first + field.offset, field.size) != 0 return true;
    }

    return false;
}

// An edit that goes on over time (a scrub, an open colour picker) of one field of every target.
// With one target it is a drag of the undo stack; with several, the values change in memory at
// once and `session_end` records them as one undo step (the stack merges only one entity's edits).
Edit_Session :: struct {
    ed: *Editor;
    field: Field;
    targets: [..] Edit_Target;
    starts: [..] u8; // the field's bytes before the edit, per target
    open: bool;
}

// Opens a session for `field` of `target` and of every other selected entity that has it.
session_begin :: (s: *Edit_Session, ed: *Editor, target: Edit_Target, field: Field) {
    if s.open session_end(s);

    s.ed = ed;
    s.field = field;
    s.targets.count = 0;
    s.starts.count = 0;

    for edit_targets(ed, target) {
        base := target_base(ed.game, it);
        if !base continue;

        array_add(*s.targets, it);
        for 0..field.size - 1 array_add(*s.starts, (base + field.offset)[it]);
    }

    if s.targets.count == 1 begin_drag(ed);

    s.open = true;
}

// Writes the field's new bytes to every target of the session.
session_write :: (s: *Edit_Session, bytes: [] u8) {
    if !s.open || bytes.count != s.field.size return;

    for s.targets {
        if s.targets.count == 1 {
            set_field_bytes(s.ed, it, s.field, bytes);
        } else {
            write_direct(s.ed, it, s.field, bytes);
        }
    }
}

// Writes one Euler lane (0 pitch, 1 yaw, 2 roll, in degrees) of a QUATERNION field; each target
// keeps its other two lanes.
session_write_lane :: (s: *Edit_Session, lane: s32, degrees: float) {
    if !s.open return;

    for target, i: s.targets {
        start := (cast(*Quat) (s.starts.data + i * s.field.size)).*;
        euler := quat_to_degrees(start);
        euler.e[lane] = degrees;

        q := quat_from_degrees(euler);
        bytes := bytes_of(*q);

        if s.targets.count == 1 set_field_bytes(s.ed, target, s.field, bytes);
        else write_direct(s.ed, target, s.field, bytes);
    }
}

// Closes the session. With several targets the changes become one undo step.
session_end :: (s: *Edit_Session) {
    if !s.open return;

    s.open = false;

    if s.targets.count == 1 {
        end_drag(s.ed);
    } else {
        finals: [..] u8;
        finals.allocator = temp;

        for s.targets {
            base := target_base(s.ed.game, it);
            for 0..s.field.size - 1 array_add(*finals, ifx base then (base + s.field.offset)[it] else cast(u8) 0);
        }

        begin_group(s.ed);

        for s.targets {
            base := target_base(s.ed.game, it);
            if !base continue;

            memcpy(base + s.field.offset, s.starts.data + it_index * s.field.size, s.field.size);
            set_field_bytes(s.ed, it, s.field, .{ s.field.size, finals.data + it_index * s.field.size });
        }

        end_group(s.ed);
    }

    s.targets.count = 0;
    s.starts.count = 0;
}

// Releases a session's memory.
session_free :: (s: *Edit_Session) {
    if s.open session_end(s);
    array_free(s.targets);
    array_free(s.starts);
}

// Writes bytes into a target without recording an undo step (the session records it at its end).
write_direct :: (ed: *Editor, target: Edit_Target, field: Field, bytes: [] u8) {
    base := target_base(ed.game, target);
    if !base return;

    memcpy(base + field.offset, bytes.data, bytes.count);
    bump_values(ed);

    if !target.raw && component_registry[target.component].type == Transform update_world_matrices(*ed.game.world);
}

// Sets a field of every target to `bytes` as one undo step. Returns false when nothing changed.
edit_all :: (ed: *Editor, target: Edit_Target, field: Field, bytes: [] u8) -> bool {
    before := ed.undo.done.count;
    s: Edit_Session;

    defer session_free(*s);

    session_begin(*s, ed, target, field);
    session_write(*s, bytes);
    session_end(*s);

    return ed.undo.done.count != before;
}

// --- Component actions ---

// The most component types the fold state tracks, and the largest component "copy values" can hold.
MAX_FOLDABLE :: 512;

// What "copy values" keeps: one component's values.
Inspector_Clipboard :: struct {
    component: s32 = -1;
    bytes: [..] u8;
}

// The inspector's state that outlives its widgets: the clipboard and the folded cards. There is one
// editor window, so one of each.
Inspector_State :: struct {
    clipboard: Inspector_Clipboard;
    folded: [MAX_FOLDABLE] bool; // by component id: the card is folded
}

inspector_state: Inspector_State;

// Forgets the clipboard and unfolds every card.
reset_inspector_state :: () {
    inspector_state.clipboard.component = -1;
    for 0..MAX_FOLDABLE - 1 inspector_state.folded[it] = false;
}

// Whether the cards of a component type are folded.
component_folded :: (id: s32) -> bool {
    return id >= 0 && id < MAX_FOLDABLE && inspector_state.folded[id];
}

// Folds or unfolds the cards of a component type, and rebuilds the inspector.
set_component_folded :: (ed: *Editor, id: s32, folded: bool) {
    if id < 0 || id >= MAX_FOLDABLE || component_folded(id) == folded return;

    inspector_state.folded[id] = folded;
    bump_structure(ed);
}

// The entities a component action reaches: the selected entities that have the component, or `e`.
// In temporary storage.
action_entities :: (ed: *Editor, e: Entity, id: s32) -> [..] Entity {
    list: [..] Entity;
    list.allocator = temp;

    if ed.selection.count > 1 && is_selected(ed, e) {
        for ed.selection if has_raw(*ed.game.world, it, id) array_add(*list, it);
    }

    if !list.count array_add(*list, e);

    return list;
}

// Whether a member is a value the inspector shows, so reset and paste touch it.
is_value_field :: (field: Field) -> bool {
    return field.kind != .HEADER && field.kind != .NONE;
}

// Sets every visible field of the component to its default, undoably. Hidden members (the engine's
// own handles) are left alone. Returns whether anything changed.
reset_component :: (ed: *Editor, e: Entity, info: *Component_Info) -> bool {
    // The default value is what a fresh component of the type holds: make one in a world of its own.
    scratch_world: World;

    defer free(*scratch_world);

    owner := spawn(*scratch_world);

    add_raw(*scratch_world, owner, info.id, null);

    return apply_component_bytes(ed, e, info, component_pointer(*scratch_world, owner, info.id), tprint("Reset %", info.name));
}

// Copies the visible values of a component into the inspector's clipboard.
copy_component :: (ed: *Editor, e: Entity, info: *Component_Info) -> bool {
    base := component_pointer(*ed.game.world, e, info.id);
    if !base return false;

    clipboard := *inspector_state.clipboard;
    clipboard.component = info.id;
    clipboard.bytes.allocator = context.default_allocator; // it outlives any one editor
    array_resize(*clipboard.bytes, info.size);
    memcpy(clipboard.bytes.data, base, info.size);

    return true;
}

// Whether the clipboard holds values of this component type.
can_paste_component :: (info: *Component_Info) -> bool {
    return inspector_state.clipboard.component == info.id;
}

// Writes the clipboard's values into the component, undoably. Returns whether anything changed.
paste_component :: (ed: *Editor, e: Entity, info: *Component_Info) -> bool {
    if !can_paste_component(info) return false;
    return apply_component_bytes(ed, e, info, inspector_state.clipboard.bytes.data, tprint("Paste %", info.name));
}

// Writes the visible fields of `source` (a whole component's bytes) into the component of `e`, and
// of every selected entity that has it, as one undo step.
apply_component_bytes :: (ed: *Editor, e: Entity, info: *Component_Info, source: *u8, label: string) -> bool {
    fields := struct_fields(info.info,, temp);
    before := ed.undo.done.count;

    begin_group(ed);

    for entity: action_entities(ed, e, info.id) {
        target := component_target(entity, info.id);

        for fields {
            if !is_value_field(it) continue;
            set_field_bytes(ed, target, it, .{ it.size, source + it.offset });
        }
    }

    end_group(ed);

    // Name the step after the action: the last command of the group.
    if ed.undo.done.count > before {
        for i: before..ed.undo.done.count - 1 {
            Basic.free(ed.undo.done[i].label.data);
            ed.undo.done[i].label = label_copy(label);
        }
    }

    return ed.undo.done.count > before;
}

// Removes the component from `e` and from every selected entity that has it, as one undo step.
remove_component_all :: (ed: *Editor, e: Entity, info: *Component_Info) {
    begin_group(ed);

    for action_entities(ed, e, info.id) remove_component_cmd(ed, it, info);

    end_group(ed);
}

// Adds the component to `e` and to every selected entity that lacks it, as one undo step.
add_component_all :: (ed: *Editor, e: Entity, info: *Component_Info) {
    begin_group(ed);

    if ed.selection.count > 1 && is_selected(ed, e) {
        // Walk a copy: each add records a command and may touch the selection.
        targets := array_copy(ed.selection,, temp);
        for targets add_component_cmd(ed, it, info);
    } else {
        add_component_cmd(ed, e, info);
    }

    end_group(ed);
}

// --- Looks ---

// The icon, tint (alpha 0: muted text) and category of a component type, by its name.
component_look :: (name: string) -> Icon, Color, string {
    if name == {
        case "Transform"; return .EMPTY, .{}, "Core";
        case "Camera"; return .CAMERA, TINT_CAMERA, "Rendering";
        case "Light"; return .LIGHT, TINT_LIGHT, "Rendering";
        case "Mesh_Renderer"; return .MESH, TINT_MESH, "Rendering";
        case "Sprite"; return .SPRITE, TINT_MESH, "Rendering";
        case "Text"; return .TEXT_UI, TINT_MESH, "Rendering";
        case "Particle_Emitter"; return .PARTICLES, TINT_PARTICLES, "Effects";
        case "Rigid_Body"; return .RIGID_BODY, TINT_PHYSICS, "Physics";
        case "Collider"; return .COLLIDER, TINT_PHYSICS, "Physics";
        case "Character_Controller"; return .CHARACTER, TINT_PHYSICS, "Physics";
        case "Audio_Source"; return .AUDIO, TINT_AUDIO, "Audio";
        case "Audio_Listener"; return .AUDIO_LISTENER, TINT_AUDIO, "Audio";
        case "Animator"; return .ANIMATOR, TINT_SCRIPT, "Animation";
        case "Property_Animator"; return .ANIMATOR, TINT_SCRIPT, "Animation";
        case "Behaviour"; return .SCRIPT, TINT_SCRIPT, "Scripts";
        case "Spin"; return .SCRIPT, TINT_SCRIPT, "Scripts";
        case "Prefab_Instance"; return .PREFAB, TINT_PREFAB, "Prefabs";
        case "Nav_Agent"; return .NAV_AGENT, TINT_NAV, "Navigation";
        case "Nav_Obstacle"; return .NAV_OBSTACLE, TINT_NAV, "Navigation";
        case "Nav_Surface"; return .NAV_SURFACE, TINT_NAV, "Navigation";
        case "Nav_Link"; return .OFFMESH_LINK, TINT_NAV, "Navigation";
    }

    if begins_with(name, "Nav_") return .NAV, TINT_NAV, "Navigation";

    return .GEAR, .{}, "Other";
}

// The icon of a component on an entity: a light's depends on its kind.
component_icon :: (ed: *Editor, e: Entity, info: *Component_Info) -> Icon, Color {
    icon, tint, _ := component_look(info.name);

    if is_script(ed.game, info) return .SCRIPT, TINT_SCRIPT;

    if info.type == Light {
        light := get(*ed.game.world, e, Light);

        if light {
            if light.kind == .DIRECTIONAL icon = .SUN;
            else if light.kind == .SPOT icon = .SPOT_LIGHT;
        }
    }

    return icon, tint;
}

// A member or type name as words: "cast_shadows" is "Cast Shadows", "DIRECTIONAL" is "Directional".
// Interned, so it is good for the life of the program.
pretty_name :: (name: string) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    all_caps := true;
    for name if it >= #char "a" && it <= #char "z" all_caps = false;

    start_of_word := true;

    for name {
        c := it;

        if c == #char "_" {
            append(*builder, " ");
            start_of_word = true;
            continue;
        }

        if start_of_word && c >= #char "a" && c <= #char "z" c -= 32;
        else if !start_of_word && all_caps && c >= #char "A" && c <= #char "Z" c += 32;

        append(*builder, string.{ 1, *c });
        start_of_word = false;
    }

    return intern(builder_to_string(*builder,, temp));
}
