// Hot reload: swapping a shared library of game code into a running game.
//
// A library is built from a project's `scripts/` (game code) or `editor/` (editor plugins) folder by
// `modules/Script_Build`'s `build_hot_library`. It carries its own copy of the engine, so it has its own globals and
// its own type table; what it must share with the program it joins is passed through a `Hot_Link`: the `Game`, the
// program's `context` (so memory the library allocates belongs to the program), the component registry and a few
// procedures. A component's id is the same on both sides, because the library asks the program for it by name.
//
// `reload_library(game, "scripts", path)` loads the library at `path` beside the one the slot "scripts" holds, lets it
// register itself (`register_scripts`: components, `start` and `update`, systems), moves the live component data to any
// new layout, drops what the old library added (systems, services, script procedures) and unloads it. Call it between
// frames, never from a system. Each build must be written to a new file name: a library that is already open is not
// loaded again.
//
// What carries over: component data, by field name. A field that kept its name and type keeps its value; a new field
// takes its default; a removed field is dropped. A component the new library no longer declares is removed from every
// entity. When a field kept its name but changed its type, its data cannot carry over: those fields take their
// defaults and the result is `.RESTART_NEEDED`, which tells the caller to restart the play session.
//
// Strings in components are interned by the program before a library goes, so they stay readable.
//
// What does not carry over: pointers into the old library's memory that the program itself kept (a procedure stored
// in a component, a `Type` held outside the registry). A library must not keep global state that has to outlive it.

// Replaces each string a component's bytes hold, from `offset` into the component, with the program's interned copy.
// A string can point into the library that wrote it (a default, a literal in a script), and unloading the library
// takes that memory with it. `reload_library` and `unload_library` do this for the world; whatever else keeps
// component bytes across them calls it first, while the library is still loaded.
//
// ```jai
// name := Name.{ "hero" };
// keep_component_strings(component_info(Name), 0, .{ size_of(Name), cast(*u8) *name });
// assert(name.text.data == intern("hero").data);
// ```
keep_component_strings :: (info: *Component_Info, offset: s64, bytes: [] u8) {
    // A whole component around the bytes: what lies outside them is zero, which holds no string.
    size := max(info.size, offset + bytes.count);
    whole := cast(*u8) alloc(max(size, 1),, temp);

    memset(whole, 0, size);
    memcpy(whole + offset, bytes.data, bytes.count);
    keep_strings(cast(*Type_Info) info.info, whole);
    memcpy(bytes.data, whole + offset, bytes.count);
}

// `keep_component_strings` for the value of type `info` at `data`.
keep_strings :: (info: *Type_Info, data: *u8) {
    if info.type == {
        case .STRING;
            text := cast(*string) data;
            if text.count text.* = intern(text.*);

        case .VARIANT;
            keep_strings((cast(*Type_Info_Variant) info).variant_of, data);

        case .ARRAY;
            array_info := cast(*Type_Info_Array) info;
            count := array_info.array_count;
            items := data;

            if array_info.array_type != .FIXED {
                raw := cast(*Raw_Array) data;
                count = raw.count;
                items = raw.data;
            }

            for 0..count - 1 keep_strings(array_info.element_type, items + it * array_info.element_type.runtime_size);

        case .STRUCT;
            for *member: (cast(*Type_Info_Struct) info).members {
                if member.flags & .CONSTANT || member.flags & .OVERLAY || !member.type continue;
                keep_strings(member.type, data + member.offset_in_bytes);
            }

        case; // other types hold no strings
    }
}

#if OS == .LINUX || OS == .MACOS || OS == .WINDOWS {
    #load "hot_reload.jai";
} else {
    // Libraries are not loaded on this target: no entry is ever a library's.
    adopt_library_component :: (type: Type) -> *Component_Info {
        return null;
    }
}

// The version of the `Hot_Link` layout. A library built against another version is refused.
HOT_LINK_VERSION :: 1;

// The name of the procedure a library exports for `reload_library`.
HOT_ENTRY_NAME :: "jacket_hot_attach";

// What a library's registration procedure looks like: `register_scripts` as `Script_Build` writes it.
Hot_Register :: #type (game: *Game);

// What a program hands to a library when it loads it. The library keeps the pointer, so it must stay where it is.
Hot_Link :: struct {
    version: s32;
    generation: s32; // the library's number: what it adds is marked with it
    layout: u64; // `hot_layout_stamp` of the program; the library must agree
    game: *Game;
    allocator: type_of(context.allocator); // the program's allocator: what the library allocates is the program's
    temporary_storage: type_of(context.temporary_storage); // and its temporary storage
    registry: *[..] Component_Info;
    profiler: *Profiler;
    component: (link: *Hot_Link, type: Type) -> s32;
    log: (link: *Hot_Link, level: Log_Level, text: string);
}

// Set in a library: the program it is attached to. Null in a program.
hot_link: *Hot_Link;

// Set in a library: its generation. 0 in a program.
hot_generation: s32;

// The body of a library's exported `jacket_hot_attach`: joins the library to the program and runs its registration.
// Returns false, having changed nothing, when the library was built from other engine sources than the program.
//
// ```jai,no_run
// #program_export "jacket_hot_attach"
// jacket_hot_attach :: (link: *Hot_Link) -> bool #c_call {
//     new_context: #Context;
//     new_context.allocator = link.allocator;
//     new_context.temporary_storage = link.temporary_storage;
//     push_context new_context {
//         return hot_attach(link, register_scripts);
//     }
// }
// ```
hot_attach :: (link: *Hot_Link, register: Hot_Register) -> bool {
    if link.version != HOT_LINK_VERSION || link.layout != hot_layout_stamp() return false;

    hot_link = link;
    hot_generation = link.generation;
    component_registry = link.registry.*;
    active_profiler = link.profiler;
    hot_cache_count = 0;

    register(link.game);

    return true;
}

// A hash of the engine types and the `#Context` a library and its program share. Two builds of the same engine sources,
// with the same `#add_context` modules, agree.
hot_layout_stamp :: () -> u64 {
    stamp := shape_hash(cast(*Type_Info) Game);

    stamp = mix_hash(stamp, shape_hash(cast(*Type_Info) Component_Info));
    stamp = mix_hash(stamp, shape_hash(cast(*Type_Info) Script_Info));
    stamp = mix_hash(stamp, shape_hash(cast(*Type_Info) Hot_Link));
    stamp = mix_hash(stamp, shape_hash(type_info(#Context))); // procedures read the caller's context at fixed offsets

    return stamp;
}

// A hash of what a type looks like to memory: its kind, size and, for a struct, its member names, offsets and types.
// Equal hashes mean values can be copied bytewise from one to the other. A pointer, a view and a growing array count
// only for their target's kind (and name, for a struct), so a hash never follows a cycle.
shape_hash :: (info: *Type_Info) -> u64 {
    return shape_hash(info, 0);
}

#scope_module

// Set in a library: what it already asked the program for, so a component's id costs one scan of a small array.
Hot_Cached :: struct {
    type: Type;
    id: s32;
}

hot_cache: [MAX_COMPONENTS] Hot_Cached;
hot_cache_count: s64;

// `component_info_of` inside a library: the program owns the registry, so ask it.
library_component_info :: (type: Type) -> *Component_Info {
    i := 0;

    while i < hot_cache_count {
        if hot_cache[i].type == type return *component_registry[hot_cache[i].id];
        i += 1;
    }

    id := hot_link.component(hot_link, type);

    if hot_cache_count < hot_cache.count {
        hot_cache[hot_cache_count] = .{ type, id };
        hot_cache_count += 1;
    }

    // The program may have added entries; the library shares the registry's storage, not its count.
    component_registry.count = hot_link.registry.count;

    return *component_registry[id];
}

// Keeps the registry's storage where it is: a library reads it through a copy of its header.
reserve_component_registry :: () {
    if component_registry.allocated >= MAX_COMPONENTS return;

    component_registry.allocator = context.default_allocator;
    array_reserve(*component_registry, MAX_COMPONENTS);
}

// The number of registry entries a library declared: nonzero while any exists.
hot_owned_components: s64;

#scope_file

shape_hash :: (info: *Type_Info, depth: s32) -> u64 {
    hash: u64 = 0xcbf2_9ce4_8422_2325;

    if !info return hash;

    hash = mix_hash(hash, cast(u64) info.type);
    hash = mix_hash(hash, cast(u64) info.runtime_size);

    if info.type == {
        case .STRUCT;
            struct_info := cast(*Type_Info_Struct) info;

            hash = mix_text(hash, struct_info.name);

            if depth < 6 {
                for struct_info.members {
                    if it.offset_in_bytes < 0 continue;

                    hash = mix_text(hash, it.name);
                    hash = mix_hash(hash, cast(u64) it.offset_in_bytes);
                    hash = mix_hash(hash, shape_hash(it.type, depth + 1));
                }
            }

        case .ARRAY;
            array_info := cast(*Type_Info_Array) info;
            element := array_info.element_type;

            hash = mix_hash(hash, cast(u64) array_info.array_type);
            hash = mix_hash(hash, cast,no_check(u64) array_info.array_count);

            // A fixed array holds its elements; a view or a growing array only points at them, so, as for a pointer,
            // only the kind of element counts.
            if array_info.array_type == .FIXED && depth < 6 {
                hash = mix_hash(hash, shape_hash(element, depth + 1));
            } else if element {
                hash = mix_hash(hash, cast(u64) element.type);
                if element.type == .STRUCT hash = mix_text(hash, (cast(*Type_Info_Struct) element).name);
            }

        case .POINTER;
            target := (cast(*Type_Info_Pointer) info).pointer_to;

            if target {
                hash = mix_hash(hash, cast(u64) target.type);
                if target.type == .STRUCT hash = mix_text(hash, (cast(*Type_Info_Struct) target).name);
            }

        case .ENUM;
            enum_info := cast(*Type_Info_Enum) info;

            hash = mix_text(hash, enum_info.name);

            for enum_info.names {
                hash = mix_text(hash, it);
                hash = mix_hash(hash, cast,no_check(u64) enum_info.values[it_index]);
            }

        case;
    }

    return hash;
}

mix_hash :: (hash: u64, value: u64) -> u64 {
    result := (hash ^ value) * 0x100_0000_01b3;
    return result ^ (result >> 29);
}

mix_text :: (hash: u64, text: string) -> u64 {
    result := mix_hash(hash, cast(u64) text.count);

    for text result = mix_hash(result, it);

    return result;
}
