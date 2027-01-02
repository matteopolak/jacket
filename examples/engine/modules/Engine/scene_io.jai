// Saving and loading scenes, and copying entities.
//
// A scene is text: JSON by default (`save_scene`, `load_scene`), or TOML for hand editing
// (`save_scene_toml`, `load_scene_toml`). Both hold the same tree:
//
// ```json
// { "format": "jacket-scene", "version": 1,
//   "entities": [ { "id": 0, "components": { "Name": { "text": "root" }, "Transform": { ... } } },
//                 { "id": 1, "components": { "Parent": { "entity": 0 } } } ] }
// ```
//
// Components are found by their type's name and written through type information, so any struct a
// game registers is saved without code. What is written:
//  - integers, floats, bools, strings (interned again on load), enums by name, `enum_flags` as a list of names;
//  - structs as objects and fixed or resizable arrays as lists; `Vec2/3/4`, `Quat`, the matrices
//    (column by column) as flat lists of numbers (a number that is not finite is written as 0);
//  - `Entity` references as the scene-local `id` of the entity (-1: none), remapped when loading;
//  - asset handles as the asset's name, found again by name. Every `Handle(T)` of a registered asset
//    type (see asset_types.jai); a name that is a file of the type's extensions is loaded on demand.
//    A name that cannot be found is warned about and kept, so saving again does not lose it.
//
// Left out: components marked `@Transient` (such as `World_Matrix`), entities with `Editor_Only`,
// members noted `@Hidden` or `@Transient`, and members that cannot be saved (pointers, procedures).
// The first save of a component warns about each member of the last kind.
//
// Loading is forgiving: components and fields the program does not know are skipped with a
// warning, and members missing from the file keep their defaults, so old files load into newer
// programs and the other way round. Component types must be registered before loading (using a
// type with `component_info`/`add` does that; `register_components` is for types not used yet).
// Output is deterministic: entities in creation order, components by name.
//
// Writing entities as text records what the prefab instances among them changed first (see prefabs.jai),
// so a loaded instance keeps its changes when it catches up with its prefab.
//
// ```jai,no_run
// text := scene_to_string(*game.world, *game.assets);
// result := load_scene(other_game, text);
// assert(result.ok);
// ```

// Registers the engine's own component types, so scenes can name them before anything has used them.
// `load_scene` calls it; games may call it at startup to give the components fixed ids.
register_builtin_components :: () {
    register_components(.[Name, Parent, World_Matrix, Transform, Camera, Light, Mesh_Renderer, Sprite, Text, Rigid_Body,
                          Collider, Character_Controller, Rigid_Body_2D, Collider_2D, Audio_Source, Audio_Listener, Behaviour,
                          Spin, Editor_Only, Particle_Emitter, Property_Animator, Prefab_Instance]);
}

// Registers component types so scenes can name them before anything has used them.
//
// ```jai
// Orbit :: struct {
//     speed: float = 2;
// }
// register_components(.[Orbit]);
// assert(find_component("Orbit") != null);
// ```
register_components :: (types: [] Type) {
    for types component_info_of(it);
}

// What loading a scene did.
Scene_Load :: struct {
    ok: bool;
    error: string; // why it failed, when it did (temporary storage)
    entities: [] Entity; // the entities created, in file order (temporary storage)
    warnings: s64; // things skipped: unknown components, fields and assets, bad values
}

// The scene as a JSON string (allocated with the current allocator).
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// spawn_with(*game.world, Name.{ intern("hero") }, Transform.{ position = Vec3.{ 1, 2, 3 } });
// text := scene_to_string(*game.world, *game.assets);
// defer Basic.free(text.data);
// assert(contains(text, "\"hero\""));
// ```
scene_to_string :: (world: *World, assets: *Assets) -> string {
    record_all_overrides(world, assets);

    tree := scene_tree(world, assets, saved_entities(world));
    defer Json.free_json(*tree);

    return Json.to_json(tree, pretty = true);
}

// Appends the scene as JSON to a builder.
save_scene :: (world: *World, assets: *Assets, builder: *String_Builder) {
    text := scene_to_string(world, assets);
    defer Basic.free(text.data);
    append(builder, text);
}

// Writes the scene as JSON to a file. False if the file cannot be written; an old file is then as it was.
save_scene :: (world: *World, assets: *Assets, path: string) -> bool {
    text := scene_to_string(world, assets);
    defer Basic.free(text.data);

    return write_game_file(path, text);
}

// Creates the scene's entities in the game's world (it does not clear the world first) and
// resolves asset names against the game's assets. See `Scene_Load`.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// result := load_scene(game, "{\"format\":\"jacket-scene\",\"entities\":[{\"id\":0,\"components\":{\"Name\":{\"text\":\"a\"}}}]}");
// assert(result.ok && result.entities.count == 1);
// assert(get(*game.world, result.entities[0], Name).text == "a");
// ```
load_scene :: (game: *Game, text: string) -> Scene_Load {
    scene, error := parse_scene(text);
    if error.count return .{ error = error };
    defer free(*scene);

    return load_scene(game, *scene);
}

// A scene read from text but not loaded yet: `load_scene` makes its entities. Release it with `free`.
Parsed_Scene :: struct {
    tree: Json.Json_Value;
}

// Reads a scene without touching a world, so a program can keep its scene when the text is not one. The error is
// "" when the text is a scene that this program can load.
//
// ```jai
// _, error := parse_scene("{\"entities\":3}");
// assert(error.count > 0);
// ```
parse_scene :: (text: string) -> Parsed_Scene, error: string {
    scene: Parsed_Scene;

    tree, error := Json.from_json(Json.Json_Value, text);

    if error.kind != .NONE return scene, Json.error_text(error);

    problem := scene_tree_error(*tree);

    if problem.count {
        Json.free_json(*tree);
        return scene, problem;
    }

    scene.tree = tree;

    return scene, "";
}

// `load_scene` for a scene that was parsed before.
load_scene :: (game: *Game, scene: *Parsed_Scene) -> Scene_Load {
    return load_scene_tree(*game.world, *game.assets, *scene.tree, NO_ENTITY);
}

// Releases a parsed scene.
free :: (scene: *Parsed_Scene) {
    Json.free_json(*scene.tree);
    scene.* = .{};
}

// `load_scene` from a file.
load_scene_file :: (game: *Game, path: string) -> Scene_Load {
    text, ok := read_game_file(path);
    if !ok return .{ error = tprint("cannot read '%'", path) };
    defer Basic.free(text.data);

    return load_scene(game, text);
}

// The scene as TOML, for scenes edited by hand. It holds the same data as the JSON form.
save_scene_toml :: (world: *World, assets: *Assets) -> string {
    record_all_overrides(world, assets);

    tree := scene_tree(world, assets, saved_entities(world));
    defer Json.free_json(*tree);

    return tree_to_toml(*tree);
}

// `load_scene` for the TOML form.
load_scene_toml :: (game: *Game, text: string) -> Scene_Load {
    tree, error := toml_to_tree(text);
    if error.count return .{ error = error };
    defer Json.free_json(*tree);

    return load_scene_tree(*game.world, *game.assets, *tree, NO_ENTITY);
}

// Serializes an entity and all its descendants to a string, for the editor's copy, paste and undo.
// Parent links to entities outside the saved set are dropped.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// a := spawn_with(*game.world, Name.{ intern("a") });
// b := spawn_with(*game.world, Name.{ intern("b") });
// set_parent(*game.world, b, a);
// text := serialize_entity(*game.world, *game.assets, a);
// defer Basic.free(text.data);
// copy := deserialize_entity(game, text);
// assert(is_valid(copy) && entity_count(*game.world) == 4);
// ```
serialize_entity :: (world: *World, assets: *Assets, e: Entity) -> string {
    record_all_overrides(world, assets, e);

    tree := scene_tree(world, assets, saved_entities(world, e));
    defer Json.free_json(*tree);

    return Json.to_json(tree, pretty = true);
}

// Creates the entities `serialize_entity` wrote and returns the root (NO_ENTITY if the text is not
// a scene). The root is put under `parent` when one is given.
deserialize_entity :: (game: *Game, text: string, parent := NO_ENTITY) -> Entity {
    tree, error := Json.from_json(Json.Json_Value, text);
    if error.kind != .NONE return NO_ENTITY;

    defer Json.free_json(*tree);

    result := load_scene_tree(*game.world, *game.assets, *tree, parent);
    if !result.ok || result.entities.count == 0 return NO_ENTITY;

    return result.entities[0];
}

// Duplicates an entity and everything below it: every component is copied (except transient
// ones), `Entity` references to copied entities point at the copies, and the copy of the root
// sits under the original's parent. Resizable arrays in components get their own storage (from
// the original array's allocator); pointers, slices, asset handles and interned strings are
// shared. Returns the copy of `e`, or NO_ENTITY if `e` is dead.
//
// ```jai
// world: World;
// defer free(*world);
// a := spawn_with(*world, Name.{ intern("a") }, Transform.{ position = Vec3.{ 1, 0, 0 } });
// b := spawn_with(*world, Transform.{});
// set_parent(*world, b, a);
// copy := copy_entity(*world, a);
// assert(copy != a && entity_count(*world) == 4);
// assert(get(*world, copy, Transform).position == Vec3.{ 1, 0, 0 });
// ```
copy_entity :: (world: *World, e: Entity) -> Entity {
    if !alive(world, e) return NO_ENTITY;

    // The subtree, parents before children: grow the list by every entity whose parent is in it.
    list: [..] Entity;
    list.allocator = temp;
    array_add(*list, e);

    i := 0;
    while i < list.count {
        for child: children_of(world, list[i]) array_add(*list, child);
        i += 1;
    }

    copies := NewArray(list.count, Entity,, temp);

    for original, n: list {
        copies[n] = spawn(world);

        for ref: components_of(world, original) {
            if ref.info.flags & .TRANSIENT continue;

            add_raw(world, copies[n], ref.info.id, null);

            // Adding can grow the table the original is in, so its data is found afterwards.
            if ref.info.size {
                memcpy(component_pointer(world, copies[n], ref.info.id), component_pointer(world, original, ref.info.id), ref.info.size);
            }
        }
    }

    // Point references among the copied entities at the copies.
    for copy: copies {
        for ref: components_of(world, copy) {
            if ref.info.flags & .TRANSIENT continue;
            own_arrays(cast(*Type_Info) ref.info.info, ref.data, world.allocator);
            remap_entities(cast(*Type_Info) ref.info.info, ref.data, list, copies);
        }
    }

    // The copy of the root joins the original's parent (the others already point at their copies).
    original_parent := get(world, e, Parent);
    if original_parent add(world, copies[0], Parent.{ original_parent.entity });

    return copies[0];
}

// An asset made by code, as another run of the program can make it again: its type and name, and its value as a
// scene would write it.
Carried_Asset :: struct {
    type: string;
    name: string;
    value: string;
}

// The named assets that no file holds, so only this run of the program has them: a scene that names one loads
// without it elsewhere. A type whose values a scene cannot write whole (it holds strings or pointers) is left out.
// In temporary storage.
//
// ```jai
// assets: Assets;
// defer free(*assets);
// add_material(*assets, .{ roughness = 0.25 }, "steel");
// carried := carried_assets(*assets);
// assert(carried.count == 1 && carried[0].name == "steel");
// other: Assets;
// defer free(*other);
// restore_carried_assets(*other, carried);
// assert(get(*other.materials, find(*other.materials, "steel")).roughness == 0.25);
// ```
carried_assets :: (assets: *Assets) -> [..] Carried_Asset {
    carried: [..] Carried_Asset;
    carried.allocator = temp;

    writer := Writer.{ assets = assets };

    for type: asset_types() {
        info := cast(*Type_Info) type.type;
        if !is_carried_type(info) continue;

        pool := type.pool(assets, type);

        for name: pool.names {
            if !name.count || !pool.alive[it_index] || pool.sources[it_index].path.count continue;

            value := write_value(*writer, info, pool_item(pool, info, it_index));
            defer Json.free_json(*value);

            array_add(*carried, .{ type.name, name, Json.to_json(value,, temp) });
        }
    }

    return carried;
}

// Puts the assets `carried_assets` returned into the pools, under their names. A name that is already there keeps
// what it has. The handles among their values are found by name, so the order does not matter.
restore_carried_assets :: (assets: *Assets, carried: [] Carried_Asset) {
    for carried {
        type := find_asset_type(it.type);
        if !type continue;

        pool := type.pool(assets, type);
        if find_slot(pool, it.name) >= 0 continue;

        value, error := Json.from_json(Value, it.value);
        if error.kind != .NONE continue;

        defer Json.free_json(*value);

        index, _ := type.reserve(pool, it.name);
        reader := Reader.{ assets = assets, component = it.name };
        info := cast(*Type_Info) type.type;

        read_value(*reader, info, pool_item(pool, info, index), *value, it.name);
        arrived(pool, index);
    }
}

// A string or asset name that a component's bytes point at, `offset` bytes into the component.
Component_Text :: struct {
    offset: s64;
    text: string;
}

// Makes `bytes`, which are the component's memory from `offset` on, mean the same to another run of the program.
// Strings and asset handles point into this one, so their values are returned (in temporary storage) and the bytes
// are cleared. So is everything a scene does not save, such as pointers and `@Hidden` members. False when the bytes
// cannot be carried over: they hold a list that has items.
//
// ```jai
// assets: Assets;
// defer free(*assets);
// name := Name.{ intern("hero") };
// bytes: [size_of(Name)] u8;
// memcpy(bytes.data, *name, bytes.count);
// texts, ok := detach_component_bytes(*assets, component_info(Name), 0, bytes);
// assert(ok && texts.count == 1 && texts[0].text == "hero");
// restored: [size_of(Name)] u8 = bytes;
// attach_component_bytes(*assets, component_info(Name), 0, restored, texts);
// assert((cast(*Name) restored.data).text == "hero");
// ```
detach_component_bytes :: (assets: *Assets, info: *Component_Info, offset: s64, bytes: [] u8) -> [..] Component_Text, bool {
    move: Byte_Move;
    move.assets = assets;
    move.start = offset;
    move.bytes = bytes;
    move.texts.allocator = temp;

    ok := move_value(*move, cast(*Type_Info) info.info, 0);

    return move.texts, ok;
}

// Completes bytes that `detach_component_bytes` made, possibly in an earlier run of the program: strings are interned
// here, assets are found by name and what was not carried over takes the component's default.
attach_component_bytes :: (assets: *Assets, info: *Component_Info, offset: s64, bytes: [] u8, texts: [] Component_Text) {
    defaults := cast(*u8) alloc(max(info.size, 1),, temp);

    default_component(info.id, defaults);

    move: Byte_Move;
    move.assets = assets;
    move.start = offset;
    move.bytes = bytes;
    move.defaults = defaults;
    move.texts.data = texts.data;
    move.texts.count = texts.count;

    move_value(*move, cast(*Type_Info) info.info, 0);
}

#scope_module

// The scene ids of entities outside a prefab start here, above any `source_id`.
PREFAB_FOREIGN_ID :: 1_000_000;

// The entities a scene is written from, in the order they are written: the whole world, or `root` and its descendants
// (temporary storage).
saved_entities :: (world: *World, root := NO_ENTITY) -> [..] Entity {
    saved: [..] Entity;
    saved.allocator = temp;

    for record: world.records {
        if record.archetype < 0 continue;

        e := Entity.{ cast(u32) it_index, record.generation };
        if !alive(world, e) || has(world, e, Editor_Only) continue;
        if is_valid(root) && !is_under(world, e, root) continue;

        array_add(*saved, e);
    }

    return saved;
}

// `scene_tree` for prefabs: ids by `source_id`.
scene_subtree :: (world: *World, assets: *Assets, saved: [] Entity, prefab: string) -> Json.Json_Value {
    return scene_tree(world, assets, saved, prefab);
}

// Creates the entities of a scene tree (see `load_scene`); `parent` adopts the first entity.
load_scene_value :: (world: *World, assets: *Assets, tree: *Json.Json_Value, parent: Entity) -> Scene_Load {
    return load_scene_tree(world, assets, tree, parent);
}

// Whether `e` is `root` or below it.
is_under :: (world: *World, e: Entity, root: Entity) -> bool {
    at := e;
    steps := 0;

    while is_valid(at) && steps <= world.alive_count {
        if at == root return true;
        parent := get(world, at, Parent);
        at = ifx parent then parent.entity else NO_ENTITY;
        steps += 1;
    }

    return false;
}

// A component's JSON as a scene would write it: every field there, numbers in one spelling. Entity references keep
// their ids.
normal_component :: (assets: *Assets, info: *Component_Info, value: *Json.Json_Value) -> Json.Json_Value {
    reader := Reader.{ assets = assets, component = info.name, plain_ids = true };
    writer := Writer.{ assets = assets, plain_ids = true };
    buffer := alloc(max(info.size, 1),, temp);

    default_component(info.id, buffer);
    if info.size > 0 read_value(*reader, cast(*Type_Info) info.info, buffer, value, info.name);

    return write_value(*writer, cast(*Type_Info) info.info, buffer);
}

// Reads one component's JSON into an entity, adding the component if it is missing. Fields the
// JSON does not name keep their values (so runtime state survives). `ids` maps scene ids to
// entities for references. Returns how many things were skipped with a warning.
patch_component :: (world: *World, assets: *Assets, e: Entity, info: *Component_Info, value: *Json.Json_Value, ids: [] Entity) -> s64 {
    reader: Reader;
    reader.assets = assets;
    reader.entities = ids;
    reader.component = info.name;

    if info.size == 0 {
        add_raw(world, e, info.id, null);
        return 0;
    }

    existing := component_pointer(world, e, info.id);
    if existing {
        read_value(*reader, cast(*Type_Info) info.info, existing, value, info.name);
        return reader.warnings;
    }

    buffer := alloc(info.size,, temp);

    default_component(info.id, buffer);
    read_value(*reader, cast(*Type_Info) info.info, buffer, value, info.name);
    move_in_raw(world, e, info.id, buffer);

    return reader.warnings;
}

// Entity references inside a value that name one of `from` are replaced by the matching `to`.
remap_entities :: (info: *Type_Info, data: *u8, from: [] Entity, to: [] Entity) {
    if info == cast(*Type_Info) Entity {
        e := cast(*Entity) data;
        for from if it == e.* {
            e.* = to[it_index];
            return;
        }

        return;
    }

    if info.type == {
        case .STRUCT;
            struct_info := cast(*Type_Info_Struct) info;
            for member: struct_info.members {
                if member.flags & .CONSTANT || member.flags & .OVERLAY continue;
                if !member.type || member.type.type == .POINTER || member.type.type == .PROCEDURE continue;
                remap_entities(member.type, data + member.offset_in_bytes, from, to);
            }
        case .ARRAY;
            array_info := cast(*Type_Info_Array) info;
            if array_info.array_type == .FIXED {
                for 0..array_info.array_count - 1 remap_entities(array_info.element_type, data + it * array_info.element_type.runtime_size, from, to);
            } else {
                raw := cast(*Raw_Array) data;
                for 0..raw.count - 1 remap_entities(array_info.element_type, raw.data + it * array_info.element_type.runtime_size, from, to);
            }
        case .VARIANT;
            remap_entities((cast(*Type_Info_Variant) info).variant_of, data, from, to);
        case; // other types hold no entities
    }
}

#scope_file

Basic :: #import "Basic";
Json :: #import "Extensions/Json";
Toml :: #import "Extensions/Toml";
#import "String";

Value :: Json.Json_Value;

FORMAT :: "jacket-scene";
VERSION :: 1;

// Whether writing a value of this type and reading it back loses nothing and owns nothing but lists.
is_carried_type :: (info: *Type_Info) -> bool {
    if is_float_list(info) return true;

    if info.type == {
        case .INTEGER; #through;
        case .FLOAT; #through;
        case .BOOL; #through;
        case .ENUM;
            return true;

        case .VARIANT;
            return is_carried_type((cast(*Type_Info_Variant) info).variant_of);

        case .ARRAY;
            array_info := cast(*Type_Info_Array) info;

            return array_info.array_type != .VIEW && is_carried_type(array_info.element_type);

        case .STRUCT;
            if is_handle_type(info) return asset_type_of(info) != null;

            for *member: (cast(*Type_Info_Struct) info).members {
                if member.flags & .CONSTANT || member.flags & .OVERLAY continue;
                if !is_persistent_member(member) || !is_carried_type(member.type) return false;
            }

            return true;

        case;
            return false;
    }
}

// The memory of the asset in slot `index` of a pool of `info`'s type: every pool is a `Pool_Base` and its items.
pool_item :: (pool: *Pool_Base, info: *Type_Info, index: s64) -> *u8 {
    return (cast(*Pool(u8)) pool).items.data + index * info.runtime_size;
}

// Whether `info` is one of the math types written as a flat list of floats: Linear's vectors,
// quaternion and matrices (matrices column by column).
is_float_list :: (info: *Type_Info) -> bool {
    return info == cast(*Type_Info) Vec2 || info == cast(*Type_Info) Vec3 || info == cast(*Type_Info) Vec4
        || info == cast(*Type_Info) Quat || info == cast(*Type_Info) Mat3 || info == cast(*Type_Info) Mat4;
}

// Whether a value of this type can be written to and read from a scene.
is_savable :: (info: *Type_Info) -> bool {
    if !info return false;

    if info.type == {
        case .INTEGER; return true;
        case .FLOAT; return true;
        case .BOOL; return true;
        case .STRING; return true;
        case .ENUM; return true;
        case .ARRAY; return is_savable((cast(*Type_Info_Array) info).element_type);
        case .VARIANT; return is_savable((cast(*Type_Info_Variant) info).variant_of);
        case .STRUCT;
            if info == cast(*Type_Info) Entity || is_float_list(info) return true;

            if is_handle_type(info) return asset_type_of(info) != null;

            return true;

        case; return false;
    }
}

// Whether a struct member is meant to be part of a saved value.
is_persistent_member :: (member: *Type_Info_Struct_Member) -> bool {
    if member.flags & .CONSTANT || member.flags & .OVERLAY return false;
    return !member_has_note(member, "Hidden") && !member_has_note(member, "Transient");
}

// Whether a struct member is part of a saved value.
is_saved_member :: (member: *Type_Info_Struct_Member) -> bool {
    return is_persistent_member(member) && is_savable(member.type);
}

// The component types whose unsaved members have been reported.
reported_components: [..] *Type_Info_Struct;

report_unsaved_members :: (component: *Component_Info) {
    for reported_components if it == component.info return;
    array_add(*reported_components, component.info,, context.default_allocator);
    report_unsaved_members(component.name, component.info, "", 0);
}

// Warns about each member of `info`, at any depth, that a scene should hold but cannot.
report_unsaved_members :: (component: string, info: *Type_Info_Struct, prefix: string, depth: s64) {
    for *member: info.members {
        if !is_persistent_member(member) || !member.type continue;

        path := tprint("%1%2", prefix, member.name);

        if !is_savable(member.type) {
            log("scene: component '%' member '%' (%) cannot be saved and is left out; note it @Transient if that is meant",
                component, path, cast(Type) member.type, level = .WARNING);
            continue;
        }

        type := member.type;

        while type.type == .ARRAY || type.type == .VARIANT {
            type = ifx type.type == .ARRAY then (cast(*Type_Info_Array) type).element_type else (cast(*Type_Info_Variant) type).variant_of;
        }

        // Only structs written as objects have members that can be left out.
        if type.type != .STRUCT || depth >= 6 continue;
        if type == cast(*Type_Info) Entity || type == type_info(Color) || is_float_list(type) || is_handle_type(type) continue;

        report_unsaved_members(component, cast(*Type_Info_Struct) type, tprint("%.", path), depth + 1);
    }
}

// --- Component bytes carried to another run ---

Byte_Move :: struct {
    assets: *Assets;
    start: s64; // where `bytes` begins in the component
    bytes: [] u8;
    defaults: *u8; // null when detaching; the component's default value when attaching
    texts: [..] Component_Text; // filled when detaching, read when attaching
}

// Detaches or attaches the part of the value at `at` (an offset in the component) that lies within the bytes.
move_value :: (move: *Byte_Move, info: *Type_Info, at: s64) -> bool {
    end := move.start + move.bytes.count;
    if at >= end || at + info.runtime_size <= move.start return true;

    whole := at >= move.start && at + info.runtime_size <= end;
    data := move.bytes.data + (at - move.start);

    if info.type == {
        case .INTEGER; #through;
        case .FLOAT; #through;
        case .BOOL; #through;
        case .ENUM;
            return true;

        case .VARIANT;
            return move_value(move, (cast(*Type_Info_Variant) info).variant_of, at);

        case .STRING;
            if !whole return false;

            move_text(move, null, at, data);

            return true;

        case .ARRAY;
            array_info := cast(*Type_Info_Array) info;

            if array_info.array_type == .FIXED {
                element := array_info.element_type;

                for 0..array_info.array_count - 1 {
                    if !move_value(move, element, at + it * element.runtime_size) return false;
                }

                return true;
            }

            // A list's items are memory of their own: only an empty one can be carried over.
            if !move.defaults {
                if !whole || (cast(*Raw_Array) data).count return false;
                memset(data, 0, info.runtime_size);
            }

            return true;

        case .STRUCT;
            asset := asset_type_of(info);

            if asset {
                if !whole return false;

                move_text(move, asset, at, data);

                return true;
            }

            for *member: (cast(*Type_Info_Struct) info).members {
                if member.flags & .CONSTANT || member.flags & .OVERLAY continue;

                if is_saved_member(member) {
                    if !move_value(move, member.type, at + member.offset_in_bytes) return false;
                } else {
                    move_unsaved(move, at + member.offset_in_bytes, member.type.runtime_size);
                }
            }

            return true;

        case;
            move_unsaved(move, at, info.runtime_size);
            return true;
    }
}

// A string, or an asset handle of type `asset`: by value when detaching, from its value when attaching.
move_text :: (move: *Byte_Move, asset: *Asset_Type, at: s64, data: *u8) {
    if !move.defaults {
        text := ifx asset then handle_name(move.assets, asset, data) else (cast(*string) data).*;

        array_add(*move.texts, .{ at, text });
        memset(data, 0, ifx asset then 2 * size_of(u32) else size_of(string));

        return;
    }

    for move.texts {
        if it.offset != at continue;

        if !asset {
            (cast(*string) data).* = intern(it.text);
        } else if it.text.count {
            raw := cast(*u32) data;
            raw[0], raw[1], _ = asset_handle_by_name(move.assets, asset, it.text);
        }

        return;
    }
}

// Memory that only this run understands: cleared when detaching, the default when attaching.
move_unsaved :: (move: *Byte_Move, at: s64, size: s64) {
    from := max(at, move.start);
    to := min(at + size, move.start + move.bytes.count);

    if from >= to return;

    if move.defaults memcpy(move.bytes.data + (from - move.start), move.defaults + from, to - from);
    else memset(move.bytes.data + (from - move.start), 0, to - from);
}

// --- Writing ---

Writer :: struct {
    assets: *Assets;
    ids: [] s64; // entity index -> scene id, -1 when not saved
    plain_ids: bool; // an entity's index is its scene id (see `normal_component`)
}

// The tree for `saved` (see `saved_entities`). With `prefab`, entities that are part of that prefab (see
// `Prefab_Instance`) are written with their `source_id` as scene id, so the ids mean the same in every instance; the
// others get ids that cannot clash.
scene_tree :: (world: *World, assets: *Assets, saved: [] Entity, prefab := "") -> Value {
    writer: Writer;
    writer.assets = assets;
    writer.ids = NewArray(world.records.count, s64,, temp);
    for *writer.ids it.* = -1;
    for saved writer.ids[it.index] = it_index;

    if prefab.count {
        for saved {
            member := get(world, it, Prefab_Instance);
            writer.ids[it.index] = ifx member && member.prefab == prefab then cast(s64) member.source_id else PREFAB_FOREIGN_ID + it_index;
        }
    }

    document := Json.json_object();

    Json.set(*document, "format", Json.json_string(FORMAT));
    Json.set(*document, "version", Json.json_int(VERSION));

    entities := Json.json_array();

    for saved {
        item := Json.json_object();

        Json.set(*item, "id", Json.json_int(writer.ids[it.index]));
        components := Json.json_object();

        // Components by name, so the text does not depend on registration order.
        refs := components_of(world, it);
        order := NewArray(refs.count, s64,, temp);

        for 0..refs.count - 1 order[it] = it;

        for i: 1..order.count - 1 {
            j := i;
            while j > 0 && name_less(refs[order[j]].info.name, refs[order[j - 1]].info.name) {
                order[j], order[j - 1] = order[j - 1], order[j];
                j -= 1;
            }
        }

        for index: order {
            ref := refs[index];
            if ref.info.flags & .TRANSIENT continue;

            report_unsaved_members(ref.info);
            value := write_value(*writer, cast(*Type_Info) ref.info.info, ref.data);

            Json.set(*components, ref.info.name, value);
        }

        Json.set(*item, "components", components);
        Json.push(*entities, item);
    }

    Json.set(*document, "entities", entities);

    return document;
}

// A member of an object as an integer or a string; false when it is missing or of another kind.
member_s64 :: (object: *Value, key: string) -> s64, bool {
    member := Json.get(object, key);
    if !member return 0, false;
    return Json.as_s64(member);
}

member_string :: (object: *Value, key: string) -> string, bool {
    member := Json.get(object, key);
    if !member return "", false;
    return Json.as_string(member);
}

// Whether `a` sorts before `b` by bytes.
name_less :: (a: string, b: string) -> bool {
    for 0..min(a.count, b.count) - 1 {
        if a[it] != b[it] return a[it] < b[it];
    }

    return a.count < b.count;
}

// The number node for a float: 0 when it is not finite, which JSON cannot hold.
float_node :: (value: float32) -> Value {
    if value != value || abs(value) > FLOAT_MAX return number_node(Json.to_json(0.0));
    return number_node(Json.to_json(value));
}

// The number node for a float, written as the shortest text that reads back to the same value.
number_node :: (text: string) -> Value {
    node: Value;
    node.kind = .NUMBER;
    node.text = text;
    return node;
}

write_value :: (writer: *Writer, info: *Type_Info, data: *u8) -> Value {
    if info.type == {
        case .INTEGER;
            integer := cast(*Type_Info_Integer) info;
            if integer.signed return Json.json_int(read_signed(info.runtime_size, data));

            return Json.json_uint(read_unsigned(info.runtime_size, data));

        case .FLOAT;
            if info.runtime_size == 4 return float_node((cast(*float32) data).*);

            value := (cast(*float64) data).*;
            if value != value || abs(value) > DFLOAT_MAX return number_node(Json.to_json(0.0));

            return number_node(Json.to_json(value));

        case .BOOL;
            return Json.json_bool((cast(*bool) data).*);

        case .STRING;
            return Json.json_string((cast(*string) data).*);

        case .ENUM;
            return write_enum(cast(*Type_Info_Enum) info, data);

        case .VARIANT;
            return write_value(writer, (cast(*Type_Info_Variant) info).variant_of, data);

        case .ARRAY;
            array_info := cast(*Type_Info_Array) info;
            element := array_info.element_type;
            list := Json.json_array();

            count := array_info.array_count;
            first := data;

            if array_info.array_type != .FIXED {
                raw := cast(*Raw_Array) data;
                count = raw.count;
                first = raw.data;
            }

            for 0..count - 1 Json.push(*list, write_value(writer, element, first + it * element.runtime_size));

            return list;

        case .STRUCT;
            return write_struct(writer, cast(*Type_Info_Struct) info, data);

        case; return Json.json_null(); // not savable
    }
}

write_enum :: (info: *Type_Info_Enum, data: *u8) -> Value {
    size := info.internal_type.runtime_size;
    value := ifx info.internal_type.signed then read_signed(size, data) else cast(s64) read_unsigned(size, data);

    if info.enum_type_flags & .FLAGS {
        list := Json.json_array();
        rest := value;

        for info.values {
            if it != 0 && (value & it) == it {
                Json.push(*list, Json.json_string(info.names[it_index]));
                rest &= ~it;
            }
        }

        if rest != 0 Json.push(*list, Json.json_int(rest));

        return list;
    }

    for info.values if it == value return Json.json_string(info.names[it_index]);

    return Json.json_int(value);
}

write_struct :: (writer: *Writer, info: *Type_Info_Struct, data: *u8) -> Value {
    if info == cast(*Type_Info_Struct) Entity {
        e := (cast(*Entity) data).*;
        id := -1;

        if writer.plain_ids && is_valid(e) id = e.index;
        else if is_valid(e) && e.index < cast(u32) writer.ids.count id = writer.ids[e.index];

        return Json.json_int(id);
    }

    if info == cast(*Type_Info_Struct) type_info(Color) {
        // sRGB bytes as `#rrggbbaa`, the form colour pickers and other tools read.
        return Json.json_string(to_hex(to_srgba8((cast(*Color) data).*), temp));
    }

    if is_float_list(cast(*Type_Info) info) {
        list := Json.json_array();

        for 0..info.runtime_size / 4 - 1 Json.push(*list, float_node((cast(*float32) data)[it]));

        return list;
    }

    asset := asset_type_of(cast(*Type_Info) info);
    if asset return Json.json_string(handle_name(writer.assets, asset, data));

    object := Json.json_object();

    for *member: info.members {
        if !is_saved_member(member) continue;
        Json.set(*object, member.name, write_value(writer, member.type, data + member.offset_in_bytes));
    }

    return object;
}

// The name of the asset a handle points at ("" for none or stale).
handle_name :: (assets: *Assets, type: *Asset_Type, data: *u8) -> string {
    raw := cast(*u32) data; // every handle is an index and a generation
    pool := type.pool(assets, type);
    name := slot_name(pool, raw[0], raw[1]);

    // Generation 0 is the empty handle; anything else pointed at an asset once.
    if !name.count && raw[1] {
        why := ifx slot_alive(pool, raw[0], raw[1]) then "has no name" else "was removed";
        log("scene: a % that % cannot be saved; the reference is left empty", type.name, why, level = .WARNING);
    }

    return name;
}

read_signed :: (size: s64, data: *u8) -> s64 {
    if size == 1 return (cast(*s8) data).*;
    if size == 2 return (cast(*s16) data).*;
    if size == 4 return (cast(*s32) data).*;
    return (cast(*s64) data).*;
}

read_unsigned :: (size: s64, data: *u8) -> u64 {
    if size == 1 return (data).*;
    if size == 2 return (cast(*u16) data).*;
    if size == 4 return (cast(*u32) data).*;
    return (cast(*u64) data).*;
}

// --- Reading ---

Reader :: struct {
    assets: *Assets;
    entities: [] Entity; // scene id -> entity
    plain_ids: bool; // a scene id is the index of its entity (see `normal_component`)
    warnings: s64;
    component: string; // for messages
}

warn :: (reader: *Reader, format: string, args: ..Any) {
    reader.warnings += 1;
    log("scene: %", tprint(format, ..args), level = .WARNING);
}

// Why a tree cannot be loaded as a scene, or "". Everything that makes a load fail is found here, before any entity
// is made.
scene_tree_error :: (tree: *Value) -> string {
    if tree.kind != .OBJECT return "a scene is a JSON object";

    format, has_format := member_string(tree, "format");
    if has_format && format != FORMAT return tprint("not a scene (format '%')", format);

    version, has_version := member_s64(tree, "version");
    if has_version && version > VERSION return tprint("scene version % is newer than this program (%)", version, VERSION);

    list := Json.get(tree, "entities");
    if !list || list.kind != .ARRAY return "the scene has no 'entities' list";

    for list.items {
        id, ok := member_s64(*it, "id");
        if !ok id = it_index;
        if id < 0 || id > 1 << 24 return tprint("entity % has a bad id", it_index);
    }

    return "";
}

// Creates the entities of a scene tree. `parent` (if valid) adopts the first entity.
load_scene_tree :: (world: *World, assets: *Assets, tree: *Value, parent: Entity) -> Scene_Load {
    result: Scene_Load;

    error := scene_tree_error(tree);

    if error.count return .{ error = error };

    register_builtin_components();

    list := Json.get(tree, "entities");
    reader: Reader;
    reader.assets = assets;

    // Entities first, so references among them can be resolved whatever the order.
    max_id: s64 = -1;

    for list.items {
        id, ok := member_s64(*it, "id");
        if !ok id = it_index;
        max_id = max(max_id, id);
    }

    reader.entities = NewArray(max_id + 1, Entity,, temp);
    created := NewArray(list.items.count, Entity,, temp);

    for list.items {
        id, ok := member_s64(*it, "id");
        if !ok id = it_index;

        e := spawn(world);

        reader.entities[id] = e;
        created[it_index] = e;
    }

    for item, entity_index: list.items {
        components := Json.get(*item, "components");
        if !components || components.kind != .OBJECT continue;

        for *member: components.members {
            reader.component = member.key;
            info := find_component(member.key);

            if !info {
                warn(*reader, "unknown component '%' skipped", member.key);
                continue;
            }

            add_component_from_json(world, *reader, created[entity_index], info, *member.value);
        }
    }

    // A parent loop in a hand-edited file would hang the scene graph: break any loops.
    for e, n: created {
        p := get(world, e, Parent);
        if !p continue;

        if !is_valid(p.entity) {
            remove_component(world, e, Parent); // a reference that was already reported
        } else if !alive(world, p.entity) || !is_acyclic(world, e) {
            warn(*reader, "entity % has an invalid parent; detached", n);
            remove_component(world, e, Parent);
        }
    }

    if is_valid(parent) && created.count && alive(world, parent) && !has(world, created[0], Parent) {
        add(world, created[0], Parent.{ parent });
    }

    result.ok = true;
    result.entities = created;
    result.warnings = reader.warnings;

    return result;
}

// Whether following parents from `e` ends at a root.
is_acyclic :: (world: *World, e: Entity) -> bool {
    at := e;
    steps := 0;

    while is_valid(at) {
        parent := get(world, at, Parent);
        if !parent break;

        at = parent.entity;
        steps += 1;
        if steps > world.alive_count return false;
        if !alive(world, at) return false;
    }

    return true;
}

add_component_from_json :: (world: *World, reader: *Reader, e: Entity, info: *Component_Info, value: *Value) {
    buffer := alloc(max(info.size, 1),, temp);
    default_component(info.id, buffer);

    if info.size > 0 read_value(reader, cast(*Type_Info) info.info, buffer, value, info.name);

    move_in_raw(world, e, info.id, buffer);
}

// Reads `value` into the memory at `data` as a value of type `info`. Mismatches are warned about
// and leave the memory as it was.
read_value :: (reader: *Reader, info: *Type_Info, data: *u8, value: *Value, path: string) -> bool {
    if info.type == {
        case .INTEGER;
            integer := cast(*Type_Info_Integer) info;
            if integer.signed {
                number, ok := Json.as_s64(value);
                if !ok {
                    warn(reader, "% is not an integer", path);
                    return false;
                }

                if !fits_signed(number, info.runtime_size) {
                    warn(reader, "% is out of range", path);
                    return false;
                }

                memcpy(data, *number, info.runtime_size);
            } else {
                // TOML keeps integers too big for it as strings of digits.
                number, ok := Json.as_u64(value);
                if !ok && value.kind == .STRING {
                    digits := number_node(value.text);
                    number, ok = Json.as_u64(*digits);
                }

                if !ok {
                    warn(reader, "% is not an unsigned integer", path);
                    return false;
                }

                if info.runtime_size < 8 && number >= (cast(u64) 1) << cast(u64) (info.runtime_size * 8) {
                    warn(reader, "% is out of range", path);
                    return false;
                }

                memcpy(data, *number, info.runtime_size);
            }

            return true;

        case .FLOAT;
            if value.kind != .NUMBER {
                warn(reader, "% is not a number", path);
                return false;
            }

            if info.runtime_size == 4 {
                number, error := Json.from_json(float32, value);
                if error.kind != .NONE {
                    warn(reader, "% is not a number", path);
                    return false;
                }

                (cast(*float32) data).* = number;
            } else {
                number, error := Json.from_json(float64, value);
                if error.kind != .NONE {
                    warn(reader, "% is not a number", path);
                    return false;
                }

                (cast(*float64) data).* = number;
            }

            return true;

        case .BOOL;
            flag, ok := Json.as_bool(value);
            if !ok {
                warn(reader, "% is not a boolean", path);
                return false;
            }

            (cast(*bool) data).* = flag;

            return true;

        case .STRING;
            text, ok := Json.as_string(value);
            if !ok {
                warn(reader, "% is not a string", path);
                return false;
            }

            (cast(*string) data).* = intern(text);

            return true;

        case .ENUM;
            return read_enum(reader, cast(*Type_Info_Enum) info, data, value, path);

        case .VARIANT;
            return read_value(reader, (cast(*Type_Info_Variant) info).variant_of, data, value, path);

        case .ARRAY;
            return read_array(reader, cast(*Type_Info_Array) info, data, value, path);

        case .STRUCT;
            return read_struct(reader, cast(*Type_Info_Struct) info, data, value, path);

        case;
            warn(reader, "% cannot be loaded", path);
            return false;
    }
}

fits_signed :: (number: s64, size: s64) -> bool {
    if size >= 8 return true;
    limit := (cast(s64) 1) << cast(u64) (size * 8 - 1);
    return number >= -limit && number < limit;
}

read_enum :: (reader: *Reader, info: *Type_Info_Enum, data: *u8, value: *Value, path: string) -> bool {
    size := info.internal_type.runtime_size;
    result: s64;

    if value.kind == .STRING {
        found := false;

        for info.names if it == value.text {
            result = info.values[it_index];
            found = true;
        }

        if !found {
            warn(reader, "% has no value '%'", path, value.text);
            return false;
        }
    } else if value.kind == .ARRAY && info.enum_type_flags & .FLAGS {
        for *item: value.items {
            if item.kind == .NUMBER {
                number, ok := Json.as_s64(item);
                if ok result |= number;
                continue;
            }

            found := false;

            for info.names if it == item.text {
                result |= info.values[it_index];
                found = true;
            }

            if !found warn(reader, "% has no flag '%'", path, item.text);
        }
    } else if value.kind == .NUMBER {
        number, ok := Json.as_s64(value);
        if !ok {
            warn(reader, "% is not an integer", path);
            return false;
        }

        result = number;
    } else {
        warn(reader, "% is not an enum value", path);
        return false;
    }

    memcpy(data, *result, size);

    return true;
}

read_array :: (reader: *Reader, info: *Type_Info_Array, data: *u8, value: *Value, path: string) -> bool {
    if value.kind != .ARRAY {
        warn(reader, "% is not a list", path);
        return false;
    }

    element := info.element_type;
    stride := element.runtime_size;

    if info.array_type == .FIXED {
        if value.items.count > info.array_count warn(reader, "% has % extra entries", path, value.items.count - info.array_count);

        for *item: value.items {
            if it_index >= info.array_count break;
            read_value(reader, element, data + it_index * stride, item, tprint("%[%]", path, it_index));
        }

        return true;
    }

    if info.array_type == .VIEW {
        warn(reader, "% is a slice and cannot be loaded", path);
        return false;
    }

    // A resizable array: allocate the elements with the current allocator, initialised to their defaults.
    free_arrays(cast(*Type_Info) info, data); // the value may hold an earlier load
    raw := cast(*Raw_Resizable) data;
    count := value.items.count;

    if count > 0 {
        memory := cast(*u8) alloc(count * stride);

        memset(memory, 0, count * stride);
        element_struct: *Type_Info_Struct;
        if element.type == .STRUCT element_struct = cast(*Type_Info_Struct) element;

        for *item: value.items {
            slot := memory + it_index * stride;
            if element_struct && element_struct.initializer element_struct.initializer(slot);
            read_value(reader, element, slot, item, tprint("%[%]", path, it_index));
        }

        raw.data = memory;
        raw.allocator = context.allocator;
    }

    raw.count = count;
    raw.allocated = count;

    return true;
}

read_struct :: (reader: *Reader, info: *Type_Info_Struct, data: *u8, value: *Value, path: string) -> bool {
    if info == cast(*Type_Info_Struct) Entity {
        id, ok := Json.as_s64(value);
        if !ok {
            warn(reader, "% is not an entity reference", path);
            return false;
        }

        if id < 0 {
            (cast(*Entity) data).* = NO_ENTITY;
            return true;
        }

        if reader.plain_ids {
            (cast(*Entity) data).* = .{ cast(u32) id, 1 };
            return true;
        }

        if id >= reader.entities.count || !is_valid(reader.entities[id]) {
            warn(reader, "% refers to entity % that is not in the scene", path, id);
            (cast(*Entity) data).* = NO_ENTITY;
            return false;
        }

        (cast(*Entity) data).* = reader.entities[id];

        return true;
    }

    if info == cast(*Type_Info_Struct) type_info(Color) return read_color(reader, cast(*Color) data, value, path);

    if is_float_list(cast(*Type_Info) info) {
        count := info.runtime_size / 4;
        if value.kind != .ARRAY || value.items.count != count {
            warn(reader, "% needs a list of % numbers", path, count);
            return false;
        }

        for *item: value.items {
            number, error := Json.from_json(float32, item);
            if error.kind != .NONE {
                warn(reader, "% has a bad number", path);
                return false;
            }

            (cast(*float32) data)[it_index] = number;
        }

        return true;
    }

    asset := asset_type_of(cast(*Type_Info) info);
    if asset return read_handle(reader, asset, data, value, path);

    if value.kind != .OBJECT {
        warn(reader, "% is not an object", path);
        return false;
    }

    for *member: value.members {
        target: *Type_Info_Struct_Member;
        for *candidate: info.members if candidate.name == member.key && is_saved_member(candidate) target = candidate;

        if !target {
            warn(reader, "unknown field '%.%' skipped", path, member.key);
            continue;
        }

        read_value(reader, target.type, data + target.offset_in_bytes, *member.value, tprint("%.%", path, member.key));
    }

    return true;
}

// Reads a colour: hex text (`#rrggbbaa`, `#rrggbb` and the short forms), or the older list of three
// or four linear floats, which scenes saved before colours were hex hold.
read_color :: (reader: *Reader, color: *Color, value: *Value, path: string) -> bool {
    if value.kind == .STRING {
        bytes, ok := from_hex(value.text);
        if !ok {
            warn(reader, "% is not a hex colour", path);
            return false;
        }

        color.* = to_linear(bytes);

        return true;
    }

    if value.kind != .ARRAY || value.items.count < 3 || value.items.count > 4 {
        warn(reader, "% needs a hex colour such as \"#ff8800ff\"", path);
        return false;
    }

    channels := float32.[0, 0, 0, 1];

    for *item: value.items {
        number, error := Json.from_json(float32, item);
        if error.kind != .NONE {
            warn(reader, "% has a bad number", path);
            return false;
        }

        channels[it_index] = number;
    }

    color.* = .{ channels[0], channels[1], channels[2], channels[3] };

    return true;
}

read_handle :: (reader: *Reader, type: *Asset_Type, data: *u8, value: *Value, path: string) -> bool {
    name, ok := Json.as_string(value);
    if !ok {
        warn(reader, "% is not an asset name", path);
        return false;
    }

    raw := cast(*u32) data;

    if name.count == 0 {
        raw[0], raw[1] = 0, 0;
        return true;
    }

    loaded: bool;
    raw[0], raw[1], loaded = asset_handle_by_name(reader.assets, type, name);

    if !loaded warn(reader, "% names the % '%', which is not loaded", path, type.name, name);

    return loaded;
}

// --- TOML ---

// The tree turned into TOML text (allocated with the current allocator; empty on failure). JSON
// objects become tables and lists become arrays. An unsigned integer too big for TOML's signed
// integers is written as a string, which `read_value` accepts back.
tree_to_toml :: (tree: *Value) -> string {
    document, error := Toml.toml_document();
    if error.kind != .NONE return "";

    defer Toml.free_toml(*document);

    build := Toml_Build.{ document = *document };

    for *member: tree.members {
        node := toml_node(*build, *member.value);
        if node Toml.insert(*document, document.root, member.key, node);
    }

    if build.failed return "";

    text, failure := Toml.to_toml(document.root);
    if failure.kind != .NONE return "";

    return text;
}

Toml_Build :: struct {
    document: *Toml.Toml_Document;
    failed: bool;
}

// A TOML node for a JSON value, or null for `null` (TOML has none).
toml_node :: (build: *Toml_Build, value: *Value) -> *Toml.Toml_Value {
    document := build.document;

    if #complete value.kind == {
        case .OBJECT;
            table, error := Toml.create(document, .TABLE);
            if error.kind != .NONE {
                build.failed = true;
                return null;
            }

            for *member: value.members {
                node := toml_node(build, *member.value);
                if node && Toml.insert(document, table, member.key, node).kind != .NONE build.failed = true;
            }

            return table;

        case .ARRAY;
            list, error := Toml.create(document, .ARRAY);
            if error.kind != .NONE {
                build.failed = true;
                return null;
            }

            for *item: value.items {
                node := toml_node(build, item);
                if node && Toml.push(document, list, node).kind != .NONE build.failed = true;
            }

            return list;

        case .STRING;
            node, error := Toml.create(document, .STRING);
            if error.kind != .NONE || Toml.set_text(document, node, value.text).kind != .NONE {
                build.failed = true;
                return null;
            }

            return node;

        case .BOOL;
            node, error := Toml.create(document, .BOOL);
            if error.kind != .NONE {
                build.failed = true;
                return null;
            }

            node.boolean = value.boolean;

            return node;

        case .NUMBER;
            integer, is_integer := Json.as_s64(value);

            if is_integer {
                node, error := Toml.create(document, .INTEGER);
                if error.kind != .NONE {
                    build.failed = true;
                    return null;
                }

                node.integer = integer;

                return node;
            }

            _, is_unsigned := Json.as_u64(value);

            if is_unsigned {
                node, error := Toml.create(document, .STRING);
                if error.kind != .NONE || Toml.set_text(document, node, value.text).kind != .NONE {
                    build.failed = true;
                    return null;
                }

                return node;
            }

            real, failure := Json.from_json(float64, value);
            node, error := Toml.create(document, .FLOAT);

            if failure.kind != .NONE || error.kind != .NONE {
                build.failed = true;
                return null;
            }

            node.real = real;

            return node;

        case .NULL; return null; // TOML has no null
    }
}

// Parses TOML into the scene tree. The second result is an error message ("" on success).
toml_to_tree :: (text: string) -> Value, string {
    document, error := Toml.parse_toml(text);
    if error.kind != .NONE return .{}, tprint("TOML: % (line %)", error.message, error.line);
    defer Toml.free_toml(*document);

    return tree_from_toml(document.root), "";
}

tree_from_toml :: (node: *Toml.Toml_Value) -> Value {
    if node.kind == {
        case .TABLE;
            object := Json.json_object();
            for member: node.members Json.set(*object, member.key, tree_from_toml(member.value));

            return object;

        case .ARRAY;
            list := Json.json_array();
            for node.items Json.push(*list, tree_from_toml(it));

            return list;

        case .STRING;
            return Json.json_string(node.text);

        case .INTEGER;
            return number_node(copy_string(tprint("%", node.integer)));

        case .FLOAT;
            real := node.real;
            if real != real || abs(real) > DFLOAT_MAX return number_node(Json.to_json(0.0));

            return number_node(Json.to_json(real));

        case .BOOL;
            return Json.json_bool(node.boolean);

        case; return Json.json_null(); // dates and times have no place in a scene
    }
}
