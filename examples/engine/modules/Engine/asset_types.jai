// The table of asset types. Everything that treats assets by kind reads it: saving and loading
// scenes (so copy, paste, undo and the play snapshot too), hot reload, and the editor's inspector,
// asset browser and thumbnails.
//
// A game adds its own type with one call, made before any component with a handle to it is used.
//
// ```jai
// Dialogue :: struct {
//     text: string;
// }
// register_asset_type(Dialogue, "dialogue", (dialogue: *Dialogue) {
//     free(dialogue.text);
// },
//     extensions = .["dialogue"], load = (bytes: string, dialogue: *Dialogue) -> bool {
//         dialogue.text = copy_string(bytes);
//         return true;
//     });
// assert(asset_type(Dialogue).name == "dialogue");
// ```

// The picture an asset type has where no thumbnail shows.
Asset_Icon :: enum u8 {
    FILE;
    MESH;
    IMAGE;
    MATERIAL;
    SOUND;
    PREFAB;
    ANIMATION;
    SKELETON;
    GRAPH;
}

// One registered asset type. Read it; `register_asset_type` makes it.
Asset_Type :: struct {
    name: string; // "mesh": names the type in the editor's drags
    label: string; // "Meshes": the plural, for lists
    icon: Asset_Icon;
    badge: string; // the short label in the corner of a tile
    extensions: [] string; // of the files that load as this type, without the dot
    index: s64; // its place in `asset_types`
    builtin: bool; // the engine's own, whose pool is a field of `Assets`
    type: Type; // the asset struct
    handle: *Type_Info_Struct; // `Handle` of it

    pool: (assets: *Assets, type: *Asset_Type) -> *Pool_Base;
    remove_slot: (pool: *Pool_Base, index: u32, generation: u32);
    release_pool: (assets: *Assets, type: *Asset_Type);
    reserve: (pool: *Pool_Base, name: string) -> u32, u32;

    // What the type can do, null where it cannot (see `register_asset_type`).
    load_file: (assets: *Assets, type: *Asset_Type, path: string) -> bool;
    reload_slot: (pool: *Pool_Base, type: *Asset_Type, index: u32, bytes: string) -> bool;
    describe: (pool: *Pool_Base, type: *Asset_Type, index: u32) -> (string, s64);
    picture: (pool: *Pool_Base, type: *Asset_Type, index: u32, pixels: [] u8, size: s64) -> bool;
    waveform: (pool: *Pool_Base, type: *Asset_Type, index: u32, peaks: [] float);
    preview: (pool: *Pool_Base, type: *Asset_Type, index: u32, mesh: *Mesh, material: *Material) -> bool;
    color: (pool: *Pool_Base, type: *Asset_Type, index: u32) -> Color;
    copy: (pool: *Pool_Base, type: *Asset_Type, index: u32, name: string) -> u32, u32;

    // The procedures registration was given, for the ones above to call.
    release_proc: *void;
    load_proc: *void;
    import_proc: *void;
    keep_proc: *void;
    describe_proc: *void;
    picture_proc: *void;
    waveform_proc: *void;
    preview_proc: *void;
    color_proc: *void;
    copy_proc: *void;
}

// Registers `T` as an asset type: `Handle(T)` members of components are saved by the asset's name,
// the inspector gets a slot for them and the asset browser lists the pool. Registering a type again
// does nothing. Everything after `name` is optional:
//
// - `release`: frees what a `T` owns; `null` for a type that owns nothing.
// - `label`: the plural for lists (default: the name with an "s").
// - `badge`: a few capitals for the corner of a tile (default: from the name).
// - `extensions`: files of these types load as `T`, on demand when a scene names one by its path.
// - `load`: parses a file's contents into a default `T`. False (after logging why) rejects it.
// - `import_file`: instead of `load`, for a file that holds more than one asset.
// - `reload_keeps`: on hot reload, carries settings from the old asset to the new one.
// - `describe`: one line about an asset and its size in elements, for lists.
// - `picture`: draws a `size` by `size` RGBA8 thumbnail; `waveform`: fills loudness peaks, 0 to 1;
//   `preview`: gives a mesh and material to render (the mesh is owned by the caller); `color`: a
//   swatch to show while there is no picture.
// - `copy`: a deep copy, which makes the asset duplicable in the browser.
register_asset_type :: ($T: Type, name: string, release: (asset: *T), label := "", icon := Asset_Icon.FILE, extensions: [] string = .[],
                        load: (bytes: string, asset: *T) -> bool = null,
                        import_file: (assets: *Assets, path: string) -> bool = null,
                        reload_keeps: (previous: *T, asset: *T) = null,
                        describe: (asset: *T) -> (string, s64) = null,
                        picture: (asset: *T, pixels: [] u8, size: s64) -> bool = null,
                        waveform: (asset: *T, peaks: [] float) = null,
                        preview: (asset: *T, mesh: *Mesh, material: *Material) -> bool = null,
                        color: (asset: *T) -> Color = null,
                        copy: (asset: *T) -> T = null, badge := "") {
    register_builtin_asset_types();
    add_asset_type(T, name, release, label, badge, icon, extensions, load, import_file, reload_keeps, describe, picture, waveform, preview, color, copy, builtin = null);
}

// Every registered type, the engine's own first.
asset_types :: () -> [] *Asset_Type {
    register_builtin_asset_types();
    return registered_types;
}

// The registration of `T`, or null.
asset_type :: ($T: Type) -> *Asset_Type {
    return asset_type_of(type_info(Handle(T)));
}

// The registration whose handles are of type `info`, or null.
asset_type_of :: (info: *Type_Info) -> *Asset_Type {
    if !is_handle_type(info) return null;

    handle := cast(*Type_Info_Struct) info;

    for asset_types() {
        // A hot-reloaded library has type info of its own, so the asset type's name decides.
        if it.handle == handle || handle_target(it.handle).name == handle_target(handle).name return it;
    }

    return null;
}

// Whether `info` is some `Handle(T)`.
is_handle_type :: (info: *Type_Info) -> bool {
    if !info || info.type != .STRUCT return false;
    return (cast(*Type_Info_Struct) info).polymorph_source_struct == type_info(Handle);
}

// The `T` of a `Handle(T)`.
handle_target :: (handle: *Type_Info_Struct) -> *Type_Info_Struct {
    offset := handle.specified_parameters[0].offset_into_constant_storage;
    return (cast(**Type_Info_Struct) (handle.constant_storage.data + offset)).*;
}

// The registration with this name, or null.
find_asset_type :: (name: string) -> *Asset_Type {
    for asset_types() if it.name == name return it;
    return null;
}

// The type that files with this path's extension load as, or null.
asset_type_for_file :: (path: string) -> *Asset_Type {
    dot := find_index_from_right(path, #char ".");
    if dot < 0 return null;

    extension := slice(path, dot + 1, path.count - dot - 1);

    for type: asset_types() {
        for type.extensions if equal_nocase(it, extension) return type;
    }

    return null;
}

// The pool of a registered type.
//
// ```jai
// assets: Assets;
// defer free(*assets);
// assert(asset_pool(*assets, Mesh) == *assets.meshes);
// ```
asset_pool :: (assets: *Assets, $T: Type) -> *Pool(T) {
    type := asset_type(T);
    assert(type != null, "% is not a registered asset type: call register_asset_type first", T);

    return cast(*Pool(T)) type.pool(assets, type);
}

// The handle of the asset at `path`, loading the file if the pool has none of that name. An empty
// handle means it cannot be read, or the type does not load from files.
load_asset :: (assets: *Assets, $T: Type, path: string) -> Handle(T) {
    pool := asset_pool(assets, T);
    h := find(pool, path);

    if !is_valid(h) && load_asset_file(assets, asset_type(T), path) h = find(pool, path);

    return h;
}

// Reads the file at `path` (relative to the asset root) into the type's pool, named by the path.
load_asset_file :: (assets: *Assets, type: *Asset_Type, path: string) -> bool {
    return type.load_file != null && type.load_file(assets, type, path);
}

// The two numbers of the handle to the asset called `name`, loading the file of that name if the
// pool has none. When there is no such asset the handle waits for it (`reserve_missing`), keeping the
// name, and `loaded` is false. Without `load_files` no file is read, now or later.
asset_handle_by_name :: (assets: *Assets, type: *Asset_Type, name: string, load_files := true) -> index: u32, generation: u32, loaded: bool {
    pool := type.pool(assets, type);
    index := find_slot(pool, name);
    file := load_files && asset_type_for_file(name) == type;

    if index < 0 && file && load_asset_file(assets, type, name) index = find_slot(pool, name);

    if index >= 0 return cast(u32) index, pool.generations[index], true;

    waiting, generation := type.reserve(pool, name);
    if file pool.sources[waiting].path = intern(name);

    return waiting, generation, false;
}

// The index of the live asset in `pool` with this name, or -1.
find_slot :: (pool: *Pool_Base, name: string) -> s64 {
    for pool.names if it == name && pool.alive[it_index] return it_index;
    return -1;
}

// Whether the handle's two numbers name a live asset of the pool.
slot_alive :: (pool: *Pool_Base, index: u32, generation: u32) -> bool {
    return index < cast(u32) pool.generations.count && pool.generations[index] == generation && pool.alive[index];
}

// The name of the asset a handle's two numbers point at, also when it is waited for ("" if stale).
slot_name :: (pool: *Pool_Base, index: u32, generation: u32) -> string {
    if generation == 0 || index >= cast(u32) pool.generations.count || pool.generations[index] != generation return "";
    if !pool.alive[index] && !pool.missing[index] return "";

    return pool.names[index];
}

// The first member of `info`, at any depth, whose handle has no registered asset type, as its
// dotted path and the handle's type. Members a scene does not hold are not looked at.
unregistered_asset_member :: (info: *Type_Info_Struct, depth := 0) -> string, *Type_Info_Struct {
    for member: info.members {
        if member.flags & .CONSTANT || member.flags & .OVERLAY || !member.type continue;
        if member_has_note(*member, "hidden") || member_has_note(*member, "transient") continue;
        if member_has_note(*member, "Hidden") || member_has_note(*member, "Transient") continue;

        type := member.type;

        while type.type == .ARRAY || type.type == .VARIANT {
            type = ifx type.type == .ARRAY then (cast(*Type_Info_Array) type).element_type else (cast(*Type_Info_Variant) type).variant_of;
        }

        if type.type != .STRUCT continue;

        if is_handle_type(type) {
            if !asset_type_of(type) return member.name, cast(*Type_Info_Struct) type;
        } else if depth < 6 {
            path, handle := unregistered_asset_member(cast(*Type_Info_Struct) type, depth + 1);
            if handle return tprint("%.%", member.name, path), handle;
        }
    }

    return "", null;
}

// Stops the program when a component holds a handle that saving would not know how to write.
check_asset_members :: (component: *Type_Info_Struct) {
    path, handle := unregistered_asset_member(component);
    if !handle return;

    asset := handle_target(handle).name;

    assert(false, "component '%' member '%' is a handle to '%', which is not a registered asset type. Call register_asset_type(%, ...) before the component is first used, or note the member @transient.",
        component.name, path, asset, asset);
}

#scope_module

registered_types: [..] *Asset_Type;

register_builtin_asset_types :: () {
    if builtins_registered return;

    builtins_registered = true;

    add_asset_type(Mesh, "mesh", release_asset, "Meshes", "MESH", .MESH, .["gltf", "glb", "obj", "fbx"],
        null, (assets: *Assets, path: string) -> bool {
            model := load_gltf(assets, path);
            defer free_model(*model);
            return model.ok;
        }, null,
        (m: *Mesh) -> string, s64 {
            return tprint("% vertices, % triangles", m.vertices.count, m.indices.count / 3), m.vertices.count;
        }, null, null,
        (source: *Mesh, mesh: *Mesh, material: *Material) -> bool {
            array_copy(*mesh.vertices, source.vertices);
            array_copy(*mesh.skin, source.skin);
            array_copy(*mesh.indices, source.indices);
            array_copy(*mesh.submeshes, source.submeshes);
            mesh.bounds = source.bounds;
            mesh.radius = source.radius;

            return true;
        }, null, null, builtin = (assets: *Assets, type: *Asset_Type) -> *Pool_Base {
            return *assets.meshes;
        });

    add_asset_type(Material, "material", release_asset, "Materials", "MAT", .MATERIAL, .["material", "mat"],
        null, null, null,
        (m: *Material) -> string, s64 {
            hex := to_hex(to_srgba8(m.base_color), temp);
            return tprint("color %, metallic %, roughness %", hex, m.metallic, m.roughness), 0;
        }, null, null,
        (source: *Material, mesh: *Mesh, material: *Material) -> bool {
            material.* = source.*;
            mesh.* = make_sphere(0.5, 48, 24);
            return true;
        },
        (m: *Material) -> Color {
            return .{ m.base_color.r, m.base_color.g, m.base_color.b, 1 };
        },
        (m: *Material) -> Material {
            return m.*;
        },
        builtin = (assets: *Assets, type: *Asset_Type) -> *Pool_Base {
            return *assets.materials;
        });

    add_asset_type(Texture, "texture", release_asset, "Textures", "TEX", .IMAGE, .["png", "jpg", "jpeg", "tga", "hdr", "bmp", "qoi"],
        (bytes: string, texture: *Texture) -> bool {
            decoded, ok := decode_texture(bytes);
            if ok texture.* = decoded;
            return ok;
        }, null,
        (previous: *Texture, texture: *Texture) {
            texture.format = previous.format;
            texture.mipmaps = previous.mipmaps;
            texture.repeat = previous.repeat;
            texture.nearest = previous.nearest;
        },
        (t: *Texture) -> string, s64 {
            return tprint("% x %", t.width, t.height), t.pixels.count;
        },
        texture_picture, null, null, null, null,
        builtin = (assets: *Assets, type: *Asset_Type) -> *Pool_Base {
            return *assets.textures;
        });

    add_asset_type(Audio_Clip, "audio", release_asset, "Audio", "SFX", .SOUND, .["wav", "ogg", "mp3"],
        (bytes: string, clip: *Audio_Clip) -> bool {
            decoded, ok := decode_sound(bytes, "");
            if ok clip.* = decoded;
            return ok;
        }, null, null,
        (c: *Audio_Clip) -> string, s64 {
            return tprint("%s", duration(c)), c.samples.count * 4;
        },
        null, waveform_peaks, null, null, null,
        builtin = (assets: *Assets, type: *Asset_Type) -> *Pool_Base {
            return *assets.clips;
        });

    add_asset_type(Prefab, "prefab", release_asset, "Prefabs", "PFB", .PREFAB, .["prefab"],
        null, (assets: *Assets, path: string) -> bool {
            return is_valid(load_prefab(assets, path));
        }, null,
        (p: *Prefab) -> string, s64 {
            return tprint("% bytes", p.text.count), p.text.count;
        },
        null, null, null, null, null,
        builtin = (assets: *Assets, type: *Asset_Type) -> *Pool_Base {
            return *assets.prefabs;
        });

    add_asset_type(Property_Clip, "property_clip", release_asset, "Property clips", "CLIP", .ANIMATION, .["anim"],
        decode_property_clip, null, null,
        (c: *Property_Clip) -> string, s64 {
            return tprint("% tracks, %s", c.tracks.count, c.duration), c.tracks.count;
        },
        null, null, null, null, null,
        builtin = (assets: *Assets, type: *Asset_Type) -> *Pool_Base {
            return *assets.property_clips;
        });

    add_asset_type(Skeleton, "skeleton", release_asset, "Skeletons", "BONE", .SKELETON, .[],
        null, null, null,
        (s: *Skeleton) -> string, s64 {
            return tprint("% joints", joint_count(s)), joint_count(s);
        },
        null, null, null, null, null,
        builtin = (assets: *Assets, type: *Asset_Type) -> *Pool_Base {
            return *assets.skeletons;
        });

    add_asset_type(Animation_Clip, "animation", release_asset, "Animations", "ANIM", .ANIMATION, .[],
        null, null, null,
        (c: *Animation_Clip) -> string, s64 {
            return tprint("% channels", c.channels.count), c.channels.count;
        },
        null, null, null, null, null,
        builtin = (assets: *Assets, type: *Asset_Type) -> *Pool_Base {
            return *assets.animation_clips;
        });

    add_asset_type(Animation_Graph, "graph", release_asset, "Animation graphs", "GRAPH", .GRAPH, .[],
        null, null, null,
        (g: *Animation_Graph) -> string, s64 {
            return tprint("% states", g.states.count), g.states.count;
        },
        null, null, null, null, null,
        builtin = (assets: *Assets, type: *Asset_Type) -> *Pool_Base {
            return *assets.graphs;
        });
}

#scope_file

#import "String";

builtins_registered: bool;

add_asset_type :: ($T: Type, name: string, release: (asset: *T), label: string, badge: string, icon: Asset_Icon, extensions: [] string,
                   load: (bytes: string, asset: *T) -> bool, import_file: (assets: *Assets, path: string) -> bool,
                   reload_keeps: (previous: *T, asset: *T), describe: (asset: *T) -> (string, s64),
                   picture: (asset: *T, pixels: [] u8, size: s64) -> bool, waveform: (asset: *T, peaks: [] float),
                   preview: (asset: *T, mesh: *Mesh, material: *Material) -> bool, color: (asset: *T) -> Color,
                   copy: (asset: *T) -> T, builtin: (assets: *Assets, type: *Asset_Type) -> *Pool_Base) {
    // A library shares the program's types and assets, but not this table.
    assert(!hot_link || builtin != null, "a hot-reloaded library cannot register asset types; register them in the program");

    info := cast(*Type_Info_Struct) type_info(Handle(T));

    for registered_types {
        if it.type == T return;
        assert(it.name != name && handle_target(it.handle).name != handle_target(info).name,
               "an asset type called '%' or % is already registered", name, T);
    }

    allocator := context.default_allocator;
    entry := New(Asset_Type,, allocator);

    entry.name = intern(name);
    entry.label = intern(ifx label.count then label else tprint("%s", name));
    entry.icon = icon;
    entry.badge = intern(ifx badge.count then badge else to_upper_copy(slice(name, 0, min(name.count, 4)),, temp));
    entry.index = registered_types.count;
    entry.type = T;
    entry.handle = info;

    owned: [..] string;
    owned.allocator = allocator;
    for extensions array_add(*owned, intern(it));

    entry.extensions = owned;

    entry.release_proc = cast(*void) release;
    entry.load_proc = cast(*void) load;
    entry.import_proc = cast(*void) import_file;
    entry.keep_proc = cast(*void) reload_keeps;
    entry.describe_proc = cast(*void) describe;
    entry.picture_proc = cast(*void) picture;
    entry.waveform_proc = cast(*void) waveform;
    entry.preview_proc = cast(*void) preview;
    entry.color_proc = cast(*void) color;
    entry.copy_proc = cast(*void) copy;

    item :: (pool: *Pool_Base, index: u32) -> *T {
        return *(cast(*Pool(T)) pool).items[index];
    }

    entry.pool = builtin;
    entry.builtin = builtin != null;

    if !builtin {
        entry.pool = (assets: *Assets, type: *Asset_Type) -> *Pool_Base {
            while assets.others.count <= type.index array_add(*assets.others, null);
            if !assets.others[type.index] assets.others[type.index] = New(Pool(T),, context.default_allocator);

            return assets.others[type.index];
        };
    }

    entry.release_pool = (assets: *Assets, type: *Asset_Type) {
        if type.builtin {
            release_pool(cast(*Pool(T)) type.pool(assets, type));
        } else if type.index < assets.others.count && assets.others[type.index] {
            pool := cast(*Pool(T)) assets.others[type.index];
            release_pool(pool);
            Basic.free(pool,, context.default_allocator);
            assets.others[type.index] = null;
        }
    };

    entry.remove_slot = (pool: *Pool_Base, index: u32, generation: u32) {
        remove_asset(cast(*Pool(T)) pool, .{ index, generation });
    };

    entry.reserve = (pool: *Pool_Base, name: string) -> u32, u32 {
        h := reserve_missing(cast(*Pool(T)) pool, name);
        return h.index, h.generation;
    };

    if load || import_file {
        entry.load_file = (assets: *Assets, type: *Asset_Type, path: string) -> bool {
            if type.import_proc return (cast((assets: *Assets, path: string) -> bool) type.import_proc)(assets, path);

            full := resolve_asset_path(assets, path);
            modified, found := game_file_info(full);
            bytes: string;
            ok := found;

            if ok bytes, ok = read_game_file(full);

            if !ok {
                log("cannot read % '%'", type.name, full, level = .WARNING);
                return false;
            }

            defer Basic.free(bytes.data);

            asset: T;

            if !(cast((bytes: string, asset: *T) -> bool) type.load_proc)(bytes, *asset) {
                log("cannot load % '%'", type.name, full, level = .WARNING);
                release_item(cast(*Pool(T)) type.pool(assets, type), *asset);
                return false;
            }

            put_asset(cast(*Pool(T)) type.pool(assets, type), asset, path, path, modified);

            return true;
        };
    }

    if load {
        entry.reload_slot = (pool: *Pool_Base, type: *Asset_Type, index: u32, bytes: string) -> bool {
            asset: T;

            if !(cast((bytes: string, asset: *T) -> bool) type.load_proc)(bytes, *asset) {
                release_item(cast(*Pool(T)) pool, *asset);
                return false;
            }

            old := item(pool, index);
            if type.keep_proc then (cast((previous: *T, asset: *T)) type.keep_proc)(old, *asset);

            release_item(cast(*Pool(T)) pool, old);
            old.* = asset;
            pool.versions[index] += 1;

            return true;
        };
    }

    if describe {
        entry.describe = (pool: *Pool_Base, type: *Asset_Type, index: u32) -> string, s64 {
            detail, size := (cast((asset: *T) -> (string, s64)) type.describe_proc)(item(pool, index));
            return detail, size;
        };
    }

    if picture {
        entry.picture = (pool: *Pool_Base, type: *Asset_Type, index: u32, pixels: [] u8, size: s64) -> bool {
            return (cast((asset: *T, pixels: [] u8, size: s64) -> bool) type.picture_proc)(item(pool, index), pixels, size);
        };
    }

    if waveform {
        entry.waveform = (pool: *Pool_Base, type: *Asset_Type, index: u32, peaks: [] float) {
            (cast((asset: *T, peaks: [] float)) type.waveform_proc)(item(pool, index), peaks);
        };
    }

    if preview {
        entry.preview = (pool: *Pool_Base, type: *Asset_Type, index: u32, mesh: *Mesh, material: *Material) -> bool {
            return (cast((asset: *T, mesh: *Mesh, material: *Material) -> bool) type.preview_proc)(item(pool, index), mesh, material);
        };
    }

    if color {
        entry.color = (pool: *Pool_Base, type: *Asset_Type, index: u32) -> Color {
            return (cast((asset: *T) -> Color) type.color_proc)(item(pool, index));
        };
    }

    if copy {
        entry.copy = (pool: *Pool_Base, type: *Asset_Type, index: u32, name: string) -> u32, u32 {
            value := (cast((asset: *T) -> T) type.copy_proc)(item(pool, index));
            h := add(cast(*Pool(T)) pool, value, name);
            return h.index, h.generation;
        };
    }

    array_add(*registered_types, entry,, allocator);
}

// A texture's thumbnail: its pixels scaled to fit, centred on a checkerboard so transparency shows.
texture_picture :: (texture: *Texture, out: [] u8, size: s64) -> bool {
    channels := 0;

    if texture.format == {
        case .RGBA8_SRGB; #through;
        case .RGBA8; channels = 4;
        case .R8; channels = 1;
        case .RGBA16F; // float pixels: no picture
    }

    if !channels || texture.width <= 0 || texture.height <= 0 || texture.pixels.count < texture.width * texture.height * channels return false;

    fit := min(cast(float) size / texture.width, cast(float) size / texture.height);
    w := max(cast(int) (texture.width * fit), 1);
    h := max(cast(int) (texture.height * fit), 1);
    x0 := (size - w) / 2;
    y0 := (size - h) / 2;

    for y: 0..size - 1 for x : 0..size - 1 {
        o := (y * size + x) * 4;
        checker: u8 = ifx ((x / 8) + (y / 8)) % 2 == 0 then 70 else 92;
        r, g, b := checker, checker, checker;

        if x >= x0 && x < x0 + w && y >= y0 && y < y0 + h {
            sx := min((x - x0) * texture.width / w, texture.width - 1);
            sy := min((y - y0) * texture.height / h, texture.height - 1);
            i := (sy * texture.width + sx) * channels;
            alpha := ifx channels == 4 then cast(int) texture.pixels[i + 3] else 255;

            blend :: (over: u8, under: u8, alpha: int) -> u8 {
                return cast(u8) ((cast(int) over * alpha + cast(int) under * (255 - alpha)) / 255);
            }

            r = blend(texture.pixels[i], r, alpha);
            g = blend(texture.pixels[ifx channels == 4 then i + 1 else i], g, alpha);
            b = blend(texture.pixels[ifx channels == 4 then i + 2 else i], b, alpha);
        }

        out[o] = r;
        out[o + 1] = g;
        out[o + 2] = b;
        out[o + 3] = 255;
    }

    return true;
}

Basic :: #import "Basic";
