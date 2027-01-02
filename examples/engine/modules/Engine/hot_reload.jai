// The program's side of hot reload: loading a library, registering it, moving component data to new layouts and
// unloading the library it replaces. hot.jai describes the whole.

// How a reload ended.
Hot_Reload_Status :: enum u8 {
    NONE; // nothing has been loaded yet
    RELOADED; // the new library runs and every component's data carried over
    RESTART_NEEDED; // the new library runs, but some component's data could not carry over: restart the play session
    FAILED; // the library was not loaded; the old one still runs
}

// What `reload_library` and `unload_library` report. `message` and `notes` are in temporary storage.
Hot_Reload_Result :: struct {
    status: Hot_Reload_Status;
    message: string; // one line: what happened, or why it failed
    notes: [..] string; // one line for each component whose layout changed, was removed or could not carry over
    migrated: s32; // components whose stored data was rewritten
}

// The reload state the game keeps: the libraries loaded, by slot, and how the last reload ended.
Hot_State :: struct {
    slots: [..] Hot_Slot;
    next_generation: s32;
    status: Hot_Reload_Status;
    message: string; // the last result's message, kept
    reloads: s64; // libraries loaded so far
    kept: [..] *u8; // copies of slice items that components held in libraries that are gone
}

// One place a library lives: "scripts" for game code, "editor" for editor plugins.
Hot_Slot :: struct {
    name: string;
    owner: s32; // marks the registry entries the slot's libraries declare
    generation: s32; // of the library that is loaded, 0 for none
    library: Shared_Library;
    binding: *Hot_Binding;
}

// What the program keeps for a loaded library. The `Hot_Link` comes first: callbacks get the link and find the rest.
Hot_Binding :: struct {
    link: Hot_Link;
    state: *Hot_State;
    game: *Game;
    owner: s32;
    loading: bool; // the library is registering itself
    declared: [..] s32; // registry entries the library named while it registered
    incoming: [..] Hot_Incoming; // entries of the slot it named: their layouts may change
    conflict: string; // set when the library disagrees with the program
    registry_before: s64;
}

// A component the previous library declared and the new one declares again.
Hot_Incoming :: struct {
    id: s32;
    type: Type;
}

// The game's reload state, made on first use.
hot_state_of :: (game: *Game) -> *Hot_State {
    found := cast(*Hot_State) find_service(game, "hot");
    if found return found;

    scripts_of(game); // attached first, so it is closed after this

    state := New(Hot_State);

    add_service(game, "hot", state, (game: *Game, data: *void) {
        state := cast(*Hot_State) data;
        scripts := cast(*Scripts) find_service(game, "scripts");

        for *state.slots {
            if scripts && it.generation discard_scripts(scripts, it.generation);

            // The registry outlives the game: what it knows of this library's components must not point into it.
            owner := it.owner;

            for *component: component_registry {
                if component.owner == owner && !component.retired stub_component(component);
            }

            close_slot(it);
        }

        for state.slots Basic.free(it.name.data);
        for state.kept Basic.free(it,, context.default_allocator);

        array_free(state.kept);

        array_free(state.slots);
        Basic.free(state.message.data);
        Basic.free(state);
    });

    return state;
}

// Replaces the library in `slot_name` ("scripts" or "editor") with the one at `path`, moving the game's data to the
// layouts it declares. Call it between frames. On `.FAILED` nothing has changed; on `.RESTART_NEEDED` the library
// runs and the data that could not carry over is reset, so the caller should restart the play session.
//
// ```jai,no_run
// result := reload_library(game, "scripts", "build/scripts-3.so");
// if result.status == .RESTART_NEEDED restart_play(game);
// log("%", result.message);
// ```
reload_library :: (game: *Game, slot_name: string, path: string) -> Hot_Reload_Result {
    result: Hot_Reload_Result;
    result.notes.allocator = temp;
    state := hot_state_of(game);
    scripts := scripts_of(game);
    world := *game.world;

    slot := find_slot(state, slot_name);

    if !slot {
        array_add(*state.slots, .{ name = copy_string(slot_name), owner = cast(s32) state.slots.count + 1 });
        slot = *state.slots[state.slots.count - 1];
    }

    if world.commands.list.count flush(world);

    keep_world_memory(state, slot.library, world);

    library, error := open_library(path);

    if error.kind != .NONE return finish(state, failed(*result, tprint("cannot load %: %", path, error.message)));

    address, found := find_symbol(library, HOT_ENTRY_NAME);

    if found.kind != .NONE {
        close_library(*library);
        return finish(state, failed(*result, tprint("% does not export %", path, HOT_ENTRY_NAME)));
    }

    attach := cast((*Hot_Link) -> bool #c_call) address;

    state.next_generation += 1;

    binding := New(Hot_Binding);
    binding.state = state;
    binding.game = game;
    binding.owner = slot.owner;
    binding.registry_before = component_registry.count;
    binding.link = .{
        version = HOT_LINK_VERSION,
        generation = state.next_generation,
        layout = hot_layout_stamp(),
        game = game,
        allocator = context.allocator,
        temporary_storage = context.temporary_storage,
        registry = *component_registry,
        profiler = *game.profiler,
        component = host_component,
        log = host_log
    };

    // What the previous library registered goes aside; a failed load puts it back.
    saved := take_scripts(scripts, slot.generation);

    reserve_component_registry();

    binding.loading = true;
    attached := attach(*binding.link);

    binding.loading = false;

    if !attached || binding.conflict.count {
        message := ifx attached then binding.conflict else "the library was built from other engine sources than this program";
        message = tprint("cannot load %: %", path, message);

        discard_binding(game, binding);
        discard_scripts(scripts, binding.link.generation);
        array_extend_scripts(*scripts.list, saved);
        close_library(*library);
        free_binding(binding);
        array_free(saved);

        return finish(state, failed(*result, message));
    }

    report: Hot_Report;

    for binding.incoming add_note(*result.notes, retarget_component(world, *component_registry[it.id], it.type, *report));

    for *component_registry {
        if it.owner != slot.owner || it.retired || has_id(binding.declared, it.id) continue;

        add_note(*result.notes, retire_component(world, it));
    }

    empty: [..] u32;

    // The scripts the library registered keep what the program knows about them: which entities have started.
    for *scripts.list {
        if it.library != binding.link.generation continue;

        it.name = component_registry[it.id].name;

        for *old: saved {
            if old.name != it.name continue;

            array_free(it.started);
            it.started = old.started;
            old.started = empty;
            break;
        }
    }

    // The previous library goes: first what it added to the game, then the library itself.
    if slot.generation {
        drop_scripts(saved);
        drop_generation(game, slot.generation);
        close_slot(slot);
    }

    array_free(saved);

    slot.library = library;
    slot.generation = binding.link.generation;
    slot.binding = binding;
    state.reloads += 1;
    count_owned_components();

    result.migrated = report.migrated;
    result.status = ifx report.impossible then Hot_Reload_Status.RESTART_NEEDED else .RELOADED;
    result.message = tprint("reloaded % (%)", slot_name, ifx report.impossible then "restart the play session" else "data carried over");

    return finish(state, result);
}

// Unloads the library in `slot_name`: what it added to the game goes, its components are removed from every entity and
// the library is closed. Nothing happens for a slot with no library.
unload_library :: (game: *Game, slot_name: string) -> Hot_Reload_Result {
    result: Hot_Reload_Result;
    result.notes.allocator = temp;
    state := hot_state_of(game);
    slot := find_slot(state, slot_name);

    if !slot || !slot.generation return finish(state, failed(*result, tprint("% holds no library", slot_name)));

    keep_world_memory(state, slot.library, *game.world);

    for *component_registry {
        if it.owner == slot.owner && !it.retired add_note(*result.notes, retire_component(*game.world, it));
    }

    drop_generation(game, slot.generation);
    close_slot(slot);
    count_owned_components();

    result.status = .RELOADED;
    result.message = tprint("unloaded %", slot_name);

    return finish(state, result);
}

// Whether `address` is in the image of the slot's library: its code or data, not what it allocated. Such memory goes
// when the library does.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// value: float;
// assert(!hot_library_holds(game, "scripts", *value));
// ```
hot_library_holds :: (game: *Game, slot_name: string, address: *void) -> bool {
    slot := find_slot(hot_state_of(game), slot_name);
    return slot != null && slot.generation != 0 && library_holds(slot.library, address);
}

// Makes a component's bytes, from `offset` into the component, outlive the slot's library: their strings are
// replaced with the program's interned copies, and slices of items in the library with copies the game keeps.
// `reload_library` and `unload_library` do this for the world; whatever else keeps component bytes across them calls
// it first, while the library is still loaded.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// name := Name.{ "hero" };
// keep_component_memory(game, "scripts", component_info(Name), 0, .{ size_of(Name), cast(*u8) *name });
// assert(name.text.data == intern("hero").data);
// ```
keep_component_memory :: (game: *Game, slot_name: string, info: *Component_Info, offset: s64, bytes: [] u8) {
    state := hot_state_of(game);
    slot := find_slot(state, slot_name);
    library: Shared_Library;

    if slot library = slot.library;

    // A whole component around the bytes: what lies outside them is zero, which holds nothing.
    size := max(info.size, offset + bytes.count);
    whole := cast(*u8) alloc(max(size, 1),, temp);

    memset(whole, 0, size);
    memcpy(whole + offset, bytes.data, bytes.count);
    keep_memory(state, library, cast(*Type_Info) info.info, whole);
    memcpy(bytes.data, whole + offset, bytes.count);
}

// Whether the slot holds a library.
hot_loaded :: (game: *Game, slot_name: string) -> bool {
    slot := find_slot(hot_state_of(game), slot_name);
    return slot != null && slot.generation != 0;
}

#scope_module

// What the registry entry of a component the program now declares itself looks like. Only a type that looks the same
// to memory is adopted: the program has no world to move data in.
adopt_component :: (entry: *Component_Info, type: Type) -> bool {
    updated := describe_component(type);

    if shape_hash(entry.info) != shape_hash(updated.info) return false;

    updated.id = entry.id;
    entry.* = updated;
    hot_owned_components -= 1;

    return true;
}

// `component_info_of` in the program, for a type it has not seen: a library may have registered it already.
adopt_library_component :: (type: Type) -> *Component_Info {
    if !hot_owned_components return null;

    info := cast(*Type_Info) type;
    if info.type != .STRUCT return null;

    name := (cast(*Type_Info_Struct) info).name;

    for *component_registry {
        if !it.owner || it.name != name continue;

        if adopt_component(it, type) return it;
    }

    return null;
}

#scope_file

Basic :: #import "Basic";
#import "Extensions/System";

#if OS == .WINDOWS {
    Windows :: #import "Windows";
} else {
    Posix :: #import "POSIX";
}

// `keep_component_memory` for every component in the world.
keep_world_memory :: (state: *Hot_State, library: Shared_Library, world: *World) {
    for archetype: world.archetypes {
        for column: archetype.columns {
            info := *component_registry[column.component];

            if !column.data continue;

            for 0..archetype.count - 1 keep_memory(state, library, cast(*Type_Info) info.info, column.data + it * column.size);
        }
    }
}

// The same for the value of type `info` at `data`.
keep_memory :: (state: *Hot_State, library: Shared_Library, info: *Type_Info, data: *u8) {
    if info.type == {
        case .STRING;
            text := cast(*string) data;
            if text.count text.* = intern(text.*);

        case .VARIANT;
            keep_memory(state, library, (cast(*Type_Info_Variant) info).variant_of, data);

        case .ARRAY;
            array_info := cast(*Type_Info_Array) info;
            element := array_info.element_type;
            count := array_info.array_count;
            items := data;

            if array_info.array_type != .FIXED {
                raw := cast(*Raw_Array) data;

                // A slice's items belong to whoever made them; those in the library go with it.
                if array_info.array_type == .VIEW && raw.count && library_holds(library, raw.data) {
                    size := raw.count * element.runtime_size;
                    copy := cast(*u8) alloc(size,, context.default_allocator);

                    memcpy(copy, raw.data, size);
                    array_add(*state.kept, copy,, context.default_allocator);
                    raw.data = copy;
                }

                count = raw.count;
                items = raw.data;
            }

            for 0..count - 1 keep_memory(state, library, element, items + it * element.runtime_size);

        case .STRUCT;
            for *member: (cast(*Type_Info_Struct) info).members {
                if member.flags & .CONSTANT || member.flags & .OVERLAY || !member.type continue;
                keep_memory(state, library, member.type, data + member.offset_in_bytes);
            }

        case; // other types hold no memory of a library's
    }
}

// Whether `address` is in the image `library` was loaded as.
library_holds :: (library: Shared_Library, address: *void) -> bool {
    if !library.handle || !address return false;

    #if OS == .WINDOWS {
        module: Windows.HMODULE;
        flags: u32 = Windows.GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | Windows.GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;

        if !Windows.GetModuleHandleExW(flags, cast(*u16) address, *module) return false;

        return cast(*void) module == library.handle;
    } else {
        entry, found := find_symbol(library, HOT_ENTRY_NAME);
        if found.kind != .NONE return false;

        theirs, ours: Posix.Dl_info;

        if !Posix.dladdr(entry, *theirs) || !Posix.dladdr(address, *ours) return false;

        return theirs.dli_fbase == ours.dli_fbase;
    }
}

// The library calls this to learn a component's id.
host_component :: (link: *Hot_Link, type: Type) -> s32 {
    binding := cast(*Hot_Binding) link;
    info := cast(*Type_Info) type;

    if info.type != .STRUCT {
        binding.conflict = "a component must be a struct";
        return 0;
    }

    name := (cast(*Type_Info_Struct) info).name;

    for *component_registry {
        if it.type == type return note_declared(binding, it.id);

        if it.name != name continue;

        if it.owner == 0 {
            // The program's own type of that name: both must look the same to memory.
            if shape_hash(it.info) != shape_hash(info) {
                binding.conflict = tprint("the program has a component % of a different layout", name);
            }

            return it.id;
        }

        if it.owner != binding.owner {
            binding.conflict = tprint("component % belongs to another slot's library", name);
            return it.id;
        }

        if binding.loading array_add(*binding.incoming, .{ it.id, type });
        else {
            // Declared while the game runs, after the library registered itself: the entry follows this version.
            report: Hot_Report;

            retarget_component(*binding.game.world, it, type, *report);
        }

        return note_declared(binding, it.id);
    }

    assert(component_registry.count < MAX_COMPONENTS, "too many component types");

    entry := describe_component(type);

    entry.id = cast(s32) component_registry.count;
    entry.owner = binding.owner;
    array_add(*component_registry, entry);
    hot_owned_components += 1;

    return note_declared(binding, entry.id);
}

host_log :: (link: *Hot_Link, level: Log_Level, text: string) {
    add_log_entry(level, text);
}

note_declared :: (binding: *Hot_Binding, id: s32) -> s32 {
    if binding.loading && !has_id(binding.declared, id) array_add(*binding.declared, id);
    return id;
}

has_id :: (list: [] s32, id: s32) -> bool {
    for list if it == id return true;
    return false;
}

find_slot :: (state: *Hot_State, name: string) -> *Hot_Slot {
    for *state.slots if it.name == name return it;
    return null;
}

failed :: (result: *Hot_Reload_Result, message: string) -> Hot_Reload_Result {
    result.status = .FAILED;
    result.message = message;

    return result.*;
}

// Keeps the last result where the editor can show it.
finish :: (state: *Hot_State, result: Hot_Reload_Result) -> Hot_Reload_Result {
    state.status = result.status;

    Basic.free(state.message.data);
    state.message = copy_string(result.message);

    return result;
}

// Closes the library a slot holds and forgets it. What it added to the game must already be gone.
close_slot :: (slot: *Hot_Slot) {
    close_library(*slot.library);

    if slot.binding {
        array_free(slot.binding.declared);
        array_free(slot.binding.incoming);
        Basic.free(slot.binding);
    }

    slot.binding = null;
    slot.generation = 0;
}

free_binding :: (binding: *Hot_Binding) {
    array_free(binding.declared);
    array_free(binding.incoming);
    Basic.free(binding);
}

// Removes what a library added to the game: its systems, services and scripts.
drop_generation :: (game: *Game, generation: s32) {
    i := game.systems.count - 1;

    while i >= 0 {
        if game.systems[i].library == generation array_ordered_remove_by_index(*game.systems, i);
        i -= 1;
    }

    i = game.services.count - 1;

    while i >= 0 {
        service := game.services[i];

        if service.library == generation {
            if service.close service.close(game, service.data);
            array_ordered_remove_by_index(*game.services, i);
        }

        i -= 1;
    }

    scripts := cast(*Scripts) find_service(game, "scripts");

    if scripts discard_scripts(scripts, generation);
}

// A failed load: what the new library added before it was refused goes, and the entries it made leave the registry.
discard_binding :: (game: *Game, binding: *Hot_Binding) {
    i := game.systems.count - 1;

    while i >= 0 {
        if game.systems[i].library == binding.link.generation array_ordered_remove_by_index(*game.systems, i);
        i -= 1;
    }

    i = game.services.count - 1;

    while i >= 0 {
        service := game.services[i];

        if service.library == binding.link.generation {
            if service.abort service.abort(game, service.data);
            else if service.close service.close(game, service.data);
            array_ordered_remove_by_index(*game.services, i);
        }

        i -= 1;
    }

    component_registry.count = binding.registry_before;
    count_owned_components();
}

// Moves the scripts of one library out of the list, in order, and returns them.
take_scripts :: (scripts: *Scripts, generation: s32) -> [..] Script_Info {
    taken: [..] Script_Info;

    if !generation return taken;

    kept: [..] Script_Info;

    for scripts.list {
        if it.library == generation array_add(*taken, it);
        else array_add(*kept, it);
    }

    array_free(scripts.list);
    scripts.list = kept;

    return taken;
}

// Puts scripts taken out back, after the ones that are there.
array_extend_scripts :: (list: *[..] Script_Info, extra: [] Script_Info) {
    for extra array_add(list, it);
}

// Frees the scripts of `generation` still in the list.
discard_scripts :: (scripts: *Scripts, generation: s32) {
    i := scripts.list.count - 1;

    while i >= 0 {
        script := *scripts.list[i];

        if script.library == generation {
            Basic.free(script.file.data);
            array_free(script.started);
            array_ordered_remove_by_index(*scripts.list, i);
        }

        i -= 1;
    }
}

// Frees scripts taken out and not put back.
drop_scripts :: (taken: [] Script_Info) {
    for taken {
        Basic.free(it.file.data);
        array_free(it.started);
    }
}

count_owned_components :: () {
    hot_owned_components = 0;

    for component_registry if it.owner hot_owned_components += 1;
}

// --- Moving stored data to a new layout ---

// What a reload tells about the layouts it changed.
Hot_Report :: struct {
    migrated: s32;
    impossible: bool; // some field's type changed: its data could not carry over
}

// A field that keeps its name and type: where it lives before and after.
Field_Move :: struct {
    from: s64;
    to: s64;
    size: s64;
}

// How one layout becomes another, by field name.
Layout_Plan :: struct {
    moves: [..] Field_Move;
    added: [..] string;
    removed: [..] string;
    changed: [..] string; // the name stayed, the type did not
    same: bool; // nothing differs: the data is already right
}

// Compares two layouts of a component field by field.
layout_plan :: (old: *Type_Info_Struct, new: *Type_Info_Struct) -> Layout_Plan {
    plan: Layout_Plan;

    plan.moves.allocator = temp;
    plan.added.allocator = temp;
    plan.removed.allocator = temp;
    plan.changed.allocator = temp;

    if old.runtime_size == new.runtime_size && shape_hash(old) == shape_hash(new) {
        plan.same = true;
        return plan;
    }

    for new.members {
        if it.offset_in_bytes < 0 continue;

        before := find_member(old, it.name);

        if !before || before.offset_in_bytes < 0 {
            array_add(*plan.added, it.name);
        } else if shape_hash(before.type) == shape_hash(it.type) {
            array_add(*plan.moves, .{ before.offset_in_bytes, it.offset_in_bytes, it.type.runtime_size });
        } else {
            array_add(*plan.changed, it.name);
        }
    }

    for old.members {
        if it.offset_in_bytes < 0 continue;

        after := find_member(new, it.name);
        if !after || after.offset_in_bytes < 0 array_add(*plan.removed, it.name);
    }

    return plan;
}

// Makes `entry` describe `type`, the library's new version of the component, and rewrites every table that stores it.
// Returns a one-line note, in temporary storage, when the layout changed, else "".
retarget_component :: (world: *World, entry: *Component_Info, type: Type, report: *Hot_Report) -> string {
    updated := describe_component(type);
    plan := layout_plan(entry.info, updated.info);

    line: string;

    if !plan.same || entry.retired || entry.size != updated.size {
        migrate_columns(world, entry.id, entry.info, updated.info, plan);
        report.migrated += 1;

        line = tprint("%: layout changed", updated.name);

        if plan.added.count line = tprint("%, new %", line, join_names(plan.added));
        if plan.removed.count line = tprint("%, dropped %", line, join_names(plan.removed));

        if plan.changed.count {
            report.impossible = true;
            line = tprint("%, type changed for % (reset to the defaults)", line, join_names(plan.changed));
        }

    }

    if entry.retired Basic.free(entry.info,, context.default_allocator);

    updated.id = entry.id;
    updated.owner = entry.owner;
    entry.* = updated;

    return line;
}

// Adds a note to the result's list unless it is empty.
add_note :: (notes: *[..] string, note: string) {
    if note.count array_add(notes, note);
}

join_names :: (names: [] string) -> string {
    builder: String_Builder;

    for names {
        if it_index append(*builder, ", ");
        append(*builder, it);
    }

    return builder_to_string(*builder,, temp);
}

// Rewrites each table's column of component `id` for the layout `new`: every row gets the new default, then the fields
// the plan keeps are copied over from the old row.
migrate_columns :: (world: *World, id: s32, old: *Type_Info_Struct, new: *Type_Info_Struct, plan: Layout_Plan) {
    new_size := new.runtime_size;

    for archetype: world.archetypes {
        column := find_column(archetype, id);
        if !column continue;

        old_size := column.size;
        old_data := column.data;
        data: *u8;

        if new_size > 0 && archetype.capacity > 0 {
            data = cast(*u8) alloc(archetype.capacity * new_size,, world.allocator);

            for row: 0..archetype.count - 1 {
                target := data + row * new_size;

                if new.initializer new.initializer(target);
                else memset(target, 0, new_size);

                if !old_data continue;

                source := old_data + row * old_size;

                for move: plan.moves {
                    memcpy(target + move.to, source + move.from, move.size);
                    memset(source + move.from, 0, move.size);
                }

                free_arrays(old, source); // those of the members that were dropped or retyped
            }
        }

        if old_data Basic.free(old_data,, world.allocator);

        column.data = data;
        column.size = new_size;
    }
}

// Removes the component from every entity and makes its entry a stub that keeps its name and id. Returns a one-line
// note in temporary storage.
retire_component :: (world: *World, entry: *Component_Info) -> string {
    holders: [..] Entity;
    holders.allocator = temp;

    for archetype: world.archetypes {
        if !has(archetype.mask, entry.id) continue;
        for 0..archetype.count - 1 array_add(*holders, archetype.entities[it]);
    }

    for holders remove_raw(world, it, entry.id);

    note := ifx holders.count
        then tprint("%: removed from % entities, its library no longer declares it", entry.name, holders.count)
        else tprint("%: removed, its library no longer declares it", entry.name);

    stub_component(entry);

    return note;
}

// Makes a library's registry entry a stub that keeps its name and id, leaving the world alone.
stub_component :: (entry: *Component_Info) {
    // The stub is the program's own memory, like interned strings kept for the whole run: the library that described the
    // component is about to go.
    stub := New(Type_Info_Struct,, context.default_allocator);
    stub.type = .STRUCT;
    stub.name = intern(entry.name);

    entry.type = null;
    entry.info = stub;
    entry.name = stub.name;
    entry.size = 0;
    entry.holds_arrays = false;
    entry.flags = .TAG | .HIDDEN;
    entry.retired = true;
}
