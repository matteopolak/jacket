// The undo/redo stack. Every edit the editor makes is a `Command` that knows how to run forwards
// and backwards. Field edits keep the bytes before and after; creating and deleting entities keep
// the entity and its descendants as scene text, so undoing a delete brings them back whole and under their old
// handles (`claim_handles`), which components and the history hold. Should a slot have been taken by an entity made
// outside the history, the new handle replaces the old one (`remap_handles`) in every command, in the selection and
// in the play snapshot.

// What a command does.
Command_Kind :: enum u8 {
    FIELD; // bytes of a component (or of a raw struct) changed
    ADD_COMPONENT;
    REMOVE_COMPONENT;
    SUBTREE; // an entity and its descendants exist or not
    REPARENT;
}

// Whether commands of this kind carry bytes of a component, so a change to the component's layout makes them stale.
uses_component :: (kind: Command_Kind) -> bool {
    return kind == .FIELD || kind == .ADD_COMPONENT || kind == .REMOVE_COMPONENT;
}

// One undoable edit.
Command :: struct {
    kind: Command_Kind;
    id: u64; // names the state the scene is in after this step; see `scene_step`
    label: string; // owned
    group: u64; // commands of one group are undone and redone together; 0 is none
    entity: Entity;
    component: s32;
    raw: *u8; // FIELD on a raw struct
    offset: s64;
    before: [..] u8; // FIELD: the bytes before; REMOVE_COMPONENT: the whole component
    after: [..] u8; // FIELD: the bytes after; ADD_COMPONENT: the whole component
    layout: u64; // REMOVE_COMPONENT: of a component whose arrays `before` owns, else 0
    merge_token: u64; // FIELD: edits with the same token and target merge into one entry (a drag)

    // SUBTREE: the entity and its descendants in scene order; `exists_after` says whether the
    // command leaves them alive. `text` holds them as scene text while they are not.
    list: [..] Entity;
    text: string; // owned
    exists_after: bool;
    parent: Entity; // SUBTREE: where the root goes; REPARENT: the parent before
    parent_after: Entity; // REPARENT
    local_before: Transform; // REPARENT: the local transform before and after
    local_after: Transform;
    has_transform: bool;
}

// The history of edits.
Undo_Stack :: struct {
    done: [..] Command;
    undone: [..] Command; // what `undo` took off `done`, newest last
    limit: s64 = 500;
    next_id: u64 = 1;
    base: u64; // the id of the state under the oldest step
    next_token: u64 = 1;
    drag_token: u64; // nonzero while a drag is open
    next_group: u64 = 1;
    group: u64; // nonzero while a group is open
    group_depth: s32;
    group_label: string; // owned: names every command recorded in the open group, or "" to keep their own
}

// Releases the commands' memory.
free_command :: (command: *Command) {
    Basic.free(command.label.data);
    Basic.free(command.text.data);

    // The removed component's arrays are the command's own, unless its layout has changed since.
    if command.kind == .REMOVE_COMPONENT && command.layout && command.before.count {
        info := *component_registry[command.component];
        if component_layout(info) == command.layout free_arrays(info.info, command.before.data);
    }

    array_free(command.before);
    array_free(command.after);
    array_free(command.list);
    command.* = .{};
}

// Releases the whole history.
free_undo :: (stack: *Undo_Stack) {
    for *stack.done free_command(it);
    for *stack.undone free_command(it);

    array_free(stack.done);
    array_free(stack.undone);
    Basic.free(stack.group_label.data);
    stack.* = .{};
}

// Whether there is something to undo.
can_undo :: (ed: *Editor) -> bool {
    return ed.undo.done.count > undo_floor(ed);
}

// How many of the oldest steps cannot be undone now. While playing these are the ones from before Play: they made the
// scene that Stop brings back.
undo_floor :: (ed: *Editor) -> s64 {
    return ifx ed.has_snapshot then ed.undo_mark else 0;
}

// Whether there is something to redo.
can_redo :: (ed: *Editor) -> bool {
    return ed.undo.undone.count > 0;
}

// The label of the edit `undo` would take back, or "".
undo_label :: (ed: *Editor) -> string {
    if !can_undo(ed) return "";
    return ed.undo.done[ed.undo.done.count - 1].label;
}

// Starts a drag: field edits made until `end_drag` with the same target merge into one history entry,
// so a slider drag is one undo step however many frames it takes.
begin_drag :: (ed: *Editor) {
    ed.undo.drag_token = ed.undo.next_token;
    ed.undo.next_token += 1;
}

// Ends the drag `begin_drag` opened.
end_drag :: (ed: *Editor) {
    ed.undo.drag_token = 0;
}

// Starts a group: the commands recorded until the matching `end_group` are one undo step.
begin_group :: (ed: *Editor) {
    if ed.undo.group_depth == 0 {
        ed.undo.group = ed.undo.next_group;
        ed.undo.next_group += 1;
    }

    ed.undo.group_depth += 1;
}

// Starts a group whose commands are all named `label` in the history: what a plugin's command, a tool stroke or a
// hook does is one step with the name the user knows it by. Inside a group that is open already the group keeps its
// own name.
begin_group_named :: (ed: *Editor, label: string) {
    if ed.undo.group_depth == 0 {
        Basic.free(ed.undo.group_label.data);
        ed.undo.group_label = copy_string(label);
    }

    begin_group(ed);
}

// Ends a group.
end_group :: (ed: *Editor) {
    if ed.undo.group_depth == 0 return;

    ed.undo.group_depth -= 1;

    if ed.undo.group_depth == 0 {
        ed.undo.group = 0;
        Basic.free(ed.undo.group_label.data);
        ed.undo.group_label = "";
    }
}

// Takes back the last edit (and the rest of its group). Returns false when there is nothing to undo.
undo :: (ed: *Editor) -> bool {
    stack := *ed.undo;

    if !can_undo(ed) return false;

    floor := undo_floor(ed);
    group := stack.done[stack.done.count - 1].group;

    while stack.done.count > floor {
        command := pop(*stack.done);
        apply_command(ed, *command, false);
        array_add(*stack.undone, command);

        if group == 0 || stack.done.count == floor || stack.done[stack.done.count - 1].group != group break;
    }

    after_scene_change(ed, true);

    return true;
}

// Does again what `undo` took back. Returns false when there is nothing to redo.
redo :: (ed: *Editor) -> bool {
    stack := *ed.undo;
    if !stack.undone.count return false;

    group := stack.undone[stack.undone.count - 1].group;

    while stack.undone.count {
        command := pop(*stack.undone);
        apply_command(ed, *command, true);
        array_add(*stack.done, command);

        if group == 0 || stack.undone.count == 0 || stack.undone[stack.undone.count - 1].group != group break;
    }

    after_scene_change(ed, true);

    return true;
}

// Forgets the history: the scene was replaced or changed behind its back, so it is in a state of its own now.
clear_undo :: (ed: *Editor) {
    next := ed.undo.next_id;

    free_undo(*ed.undo);
    ed.undo.next_id = next;
    ed.undo.base = new_step_id(*ed.undo);
    ed.undo_mark = 0; // no step from before Play is left
}

// An id no step had before.
new_step_id :: (stack: *Undo_Stack) -> u64 {
    id := stack.next_id;
    stack.next_id += 1;
    return id;
}

// The id of the state the scene is in: that of the newest step that changed it. A count of steps would not do, as
// undoing one and making another gives a different scene with as many. Steps on a struct the editor owns (render,
// physics, navigation, theme) are undoable too but are not part of the scene, and neither are those made while playing.
scene_step :: (ed: *Editor) -> u64 {
    steps := ifx ed.has_snapshot then ed.undo_mark else ed.undo.done.count;
    for < array_view(ed.undo.done, 0, steps) if !it.raw return it.id;
    return ed.undo.base;
}

// Records a finished command: it goes on the stack, the redo history is dropped and the oldest
// entries past the limit are forgotten. The command's memory now belongs to the stack. While playing the steps from
// before Play stay as they are, so the limit counts the ones made since.
push_command :: (ed: *Editor, command: Command) {
    stack := *ed.undo;
    floor := undo_floor(ed);
    cmd := command;
    cmd.group = stack.group;
    cmd.id = new_step_id(stack);

    if stack.group_label.count {
        Basic.free(cmd.label.data);
        cmd.label = label_copy(stack.group_label);
    }

    for *stack.undone free_command(it);

    stack.undone.count = 0;

    // A field edit in the middle of a drag folds into the entry the drag started.
    if cmd.kind == .FIELD && cmd.merge_token != 0 && stack.done.count > floor {
        top := *stack.done[stack.done.count - 1];

        if top.kind == .FIELD && top.merge_token == cmd.merge_token && top.entity == cmd.entity && top.component == cmd.component
            && top.raw == cmd.raw && top.offset == cmd.offset && top.after.count == cmd.after.count {
            memcpy(top.after.data, cmd.after.data, cmd.after.count);
            top.id = cmd.id;
            free_command(*cmd);
            return;
        }
    }

    array_add(*stack.done, cmd);

    while stack.done.count - floor > stack.limit {
        oldest := *stack.done[floor];

        if floor == 0 && !oldest.raw stack.base = oldest.id;
        free_command(oldest);
        array_ordered_remove_by_index(*stack.done, floor);
    }
}

// Runs a command forwards or backwards.
apply_command :: (ed: *Editor, command: *Command, forward: bool) {
    world := *ed.game.world;

    if command.kind == {
        case .FIELD;
            bytes := ifx forward then command.after else command.before;
            base := ifx command.raw then command.raw else component_pointer(world, command.entity, command.component);

            if base memcpy(base + command.offset, bytes.data, bytes.count);
            if command.raw && ed.on_raw_change.proc ed.on_raw_change.proc(ed.on_raw_change.data, command.raw);

            bump_values(ed);
            if !command.raw && component_registry[command.component].type == Name bump_structure(ed);

        case .ADD_COMPONENT;
            if forward add_raw(world, command.entity, command.component, command.after.data);
            else remove_raw(world, command.entity, command.component);

            bump_structure(ed);

        case .REMOVE_COMPONENT;
            if forward remove_raw(world, command.entity, command.component);
            else add_raw(world, command.entity, command.component, command.before.data);

            bump_structure(ed);

        case .SUBTREE;
            set_subtree_present(ed, command, command.exists_after == forward);
            bump_structure(ed);

        case .REPARENT;
            target := ifx forward then command.parent_after else command.parent;

            set_parent(world, command.entity, target);

            if command.has_transform {
                transform := get(world, command.entity, Transform);
                if transform transform.* = ifx forward then command.local_after else command.local_before;
            }

            bump_structure(ed);
    }
}

// The entities of a subtree in scene order: ascending entity index, the order `scene_to_string`
// writes them in. The list is in temporary storage.
subtree_in_scene_order :: (world: *World, root: Entity) -> [..] Entity {
    list: [..] Entity;
    list.allocator = temp;
    queue: [..] Entity;
    queue.allocator = temp;
    array_add(*queue, root);

    i := 0;
    while i < queue.count {
        array_add(*list, queue[i]);
        for child: children_of(world, queue[i]) array_add(*queue, child);
        i += 1;
    }

    // Insertion sort by index: subtrees are small and nearly sorted.
    for a: 1..list.count - 1 {
        item := list[a];
        b := a - 1;

        while b >= 0 && list[b].index > item.index {
            list[b + 1] = list[b];
            b -= 1;
        }

        list[b + 1] = item;
    }

    return list;
}

// Makes a SUBTREE command's entities exist (from its scene text) or not (saving them to the text
// first). Restored entities get new handles; the old ones are rewritten everywhere.
set_subtree_present :: (ed: *Editor, command: *Command, present: bool) {
    game := ed.game;
    world := *game.world;
    alive_now := alive(world, command.entity);

    if present == alive_now return;

    if !present {
        list := subtree_in_scene_order(world, command.entity);

        command.list.count = 0;
        for list array_add(*command.list, it);

        preview := timeline_suspend_preview(ed);
        text := serialize_entity(world, *game.assets, command.entity);

        timeline_resume_preview(ed, preview);

        Basic.free(command.text.data);
        command.text = text;

        despawn_tree(world, command.entity);

        return;
    }

    // Under their old handles, which components and the history's bytes hold.
    claim_handles(world, command.list);
    result := load_scene(game, command.text);
    if !result.ok || result.entities.count != command.list.count return;

    // The root joins its old parent again.
    if alive(world, command.parent) set_parent(world, result.entities[0], command.parent);

    remap_handles(ed, command.list, result.entities);

    // The command being run is not on either stack at the moment, so it follows by hand.
    for result.entities command.list[it_index] = it;

    command.entity = result.entities[0];
}

// Rewrites every handle in `from` to the one at the same position in `to`: in the history, the
// selection and the play snapshot. This is what keeps undo working across a restored entity.
remap_handles :: (ed: *Editor, old_handles: [] Entity, to: [] Entity) {
    if old_handles.count != to.count return;

    // A copy: `from` may be one of the lists rewritten below.
    from := NewArray(old_handles.count, Entity,, temp);
    for old_handles from[it_index] = it;

    remap_commands(*ed.undo.done, from, to);
    remap_commands(*ed.undo.undone, from, to);

    for *ed.selection it.* = remap_one(it.*, from, to);

    ed.primary = remap_one(ed.primary, from, to);
    ed.focus_entity = remap_one(ed.focus_entity, from, to);
    for *ed.snapshot_entities it.* = remap_one(it.*, from, to);
}

remap_commands :: (commands: *[..] Command, from: [] Entity, to: [] Entity) {
    for *command: commands.* {
        command.entity = remap_one(command.entity, from, to);
        command.parent = remap_one(command.parent, from, to);
        command.parent_after = remap_one(command.parent_after, from, to);
        for *command.list it.* = remap_one(it.*, from, to);
    }
}

remap_one :: (e: Entity, from: [] Entity, to: [] Entity) -> Entity {
    for from if it == e return to[it_index];
    return e;
}

// Hook for the edit procedures: refresh what depends on the world after the scene changed.
after_scene_change :: (ed: *Editor, prune: bool) {
    update_world_matrices(*ed.game.world);
    if prune prune_selection(ed);
    bump_structure(ed);
}

// Makes an owned copy of a label.
label_copy :: (text: string) -> string {
    return copy_string(text);
}
